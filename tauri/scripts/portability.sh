#!/bin/zsh
# T26a (I28 round 0): the portability ratchet. Two parts, both always run:
#  1. compile count: `cargo check --all-targets --target x86_64-pc-windows-msvc` on a throw-away copy of
#     the crate in /tmp/cortex-portability/tauri/src-tauri, counting distinct errors in `src/`: code + file
#     + line + message, where the message is the one rustc renders (it carries the column, so two errors on
#     one line are two; the lib and lib-test targets report the same error twice, counted once). The copy
#     keeps the repo layout (`tauri/src` is mirrored next to it: `include_str!` reads from it) and gets
#     the three I28 changes so the check reaches Cortex's own code from a Mac: rusqlite
#     without `bundled` (SQLite's C needs the Windows SDK headers), a placeholder `icons/icon.ico` when the
#     crate has none, and a stub `llvm-rc` on PATH (tauri-build compiles a Windows resource file). The repo
#     crate is never modified. The target dir persists between runs (warm runs are incremental).
#  2. lint: Unix/macOS-only APIs in `tauri/src-tauri/src/**/*.rs` (whole-line comments excluded), counted
#     per file and pattern, checked against `tauri/portability-allowlist.json`. `src/platform/` is always
#     allowed.
# Fails when the error count exceeds `tauri/portability-baseline.json`, when a file outside the allowlist
# has a hit or a count exceeds its entry, or when the baseline or an allowlist entry is higher than in
# `git show HEAD:` (both only shrink). Prints one JSON line on stdout; details on stderr. Exit 0/1.
#
# Options:
#   --no-tests              plain `cargo check` (lib + bin only); for measurements, same rules
#   --generate-allowlist    rewrite the allowlist from today's tree (raising an entry still fails)
# Env: CORTEX_PORTABILITY_DIR (default /tmp/cortex-portability).
# Prerequisite: `rustup target add x86_64-pc-windows-msvc` (never installed by this script).
set -u
REPO="${0:A:h:h:h}"
export PORTABILITY_REPO="$REPO"
export PORTABILITY_WORK="${CORTEX_PORTABILITY_DIR:-/tmp/cortex-portability}"
exec python3 -I - "$@" <<'PY'
import hashlib, json, os, re, shutil, subprocess, sys, time

REPO = os.environ["PORTABILITY_REPO"]
WORK = os.environ["PORTABILITY_WORK"]
TARGET = "x86_64-pc-windows-msvc"
CRATE_REL = "tauri/src-tauri"
CRATE = os.path.join(REPO, CRATE_REL)
COPY = os.path.join(WORK, CRATE_REL)
# Mirrored next to the crate, as in the repo: `include_str!("../../src/...")` reads from it.
FRONTEND_REL = "tauri/src"
TARGET_DIR = os.path.join(WORK, "target")
BASELINE_REL = "tauri/portability-baseline.json"
ALLOWLIST_REL = "tauri/portability-allowlist.json"
PLATFORM_PREFIX = CRATE_REL + "/src/platform/"

args = sys.argv[1:]
with_tests = "--no-tests" not in args
generate = "--generate-allowlist" in args

# Pattern name -> regex. Names are the keys of the allowlist.
PATTERNS = {
    "std::os::unix": r"std::os::unix",
    "libc::": r"\blibc::",
    "PermissionsExt": r"\bPermissionsExt\b",
    "OpenOptionsExt": r"\bOpenOptionsExt\b",
    "MetadataExt": r"\bMetadataExt\b",
    "CommandExt": r"\bCommandExt\b",
    "ExitStatusExt": r"\bExitStatusExt\b",
    "process_group": r"process_group",
    "/bin/sh": r"/bin/sh\b",
    "/bin/zsh": r"/bin/zsh\b",
    "SHELL": r"\"\$SHELL\"|\bvar(?:_os)?\(\s*\"SHELL\"\s*\)",
    "Library/Application Support": r"Library/Application Support",
    ".Trash": r"\.Trash\b",
    "getpwuid": r"\bgetpwuid",
    "flock": r"\bflock\b|\bLOCK_EX\b",
    "O_NOFOLLOW": r"\bO_NOFOLLOW\b",
}
COMPILED = {k: re.compile(v) for k, v in PATTERNS.items()}


def log(msg):
    print(msg, file=sys.stderr)


def read_json(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def head_json(rel):
    r = subprocess.run(["git", "-C", REPO, "show", "HEAD:" + rel], capture_output=True)
    if r.returncode != 0:
        return None
    try:
        return json.loads(r.stdout)
    except ValueError:
        return None


# ---------------------------------------------------------------- lint
def lint():
    counts = {}
    src = os.path.join(CRATE, "src")
    for root, dirs, files in os.walk(src):
        dirs.sort()
        for name in sorted(files):
            if not name.endswith(".rs"):
                continue
            path = os.path.join(root, name)
            rel = os.path.relpath(path, REPO)
            with open(path, encoding="utf-8", errors="replace") as f:
                for line in f:
                    s = line.lstrip()
                    if s.startswith("//") or s.startswith("/*") or s.startswith("*"):
                        continue
                    for pat, rx in COMPILED.items():
                        n = len(rx.findall(line))
                        if n:
                            counts.setdefault(rel, {}).setdefault(pat, 0)
                            counts[rel][pat] += n
    return counts


# ---------------------------------------------------------------- compile count
def sync_copy():
    mirror(CRATE, COPY, GENERATED)
    mirror(os.path.join(REPO, FRONTEND_REL), os.path.join(WORK, FRONTEND_REL), set())


def mirror(src, dst, keep):
    """Mirror src (without target/ and gen/) into dst, writing only changed files so cargo stays warm."""
    wanted = set()
    for root, dirs, files in os.walk(src):
        rel_root = os.path.relpath(root, src)
        if rel_root == ".":
            dirs[:] = [d for d in dirs if d not in ("target", "gen")]
        for name in files:
            rel = os.path.normpath(os.path.join(rel_root, name))
            wanted.add(rel)
            with open(os.path.join(root, name), "rb") as f:
                write_if_changed(os.path.join(dst, rel), f.read())
    for root, dirs, files in os.walk(dst):
        rel_root = os.path.relpath(root, dst)
        if rel_root == ".":
            dirs[:] = [d for d in dirs if d not in ("target", "gen")]
        for name in files:
            rel = os.path.normpath(os.path.join(rel_root, name))
            if rel not in wanted and rel not in keep:
                os.remove(os.path.join(root, name))


GENERATED = {"icons/icon.ico"}


def write_if_changed(path, data):
    try:
        with open(path, "rb") as f:
            if f.read() == data:
                return
    except OSError:
        pass
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


def placeholder_ico():
    # A valid 1x1 32-bit ICO: header, one directory entry, a BITMAPINFOHEADER, one pixel, the AND mask.
    import struct
    bmp = struct.pack("<IiiHHIIiiII", 40, 1, 2, 1, 32, 0, 8, 0, 0, 0, 0) + b"\0\0\0\0" + b"\0\0\0\0"
    head = struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 1, 1, 0, 0, 1, 32, len(bmp), 22)
    return head + bmp


def apply_i28_changes():
    # (1) rusqlite without `bundled`, in the copy only.
    toml_path = os.path.join(COPY, "Cargo.toml")
    toml = open(toml_path, encoding="utf-8").read()
    patched = re.sub(r'(rusqlite\s*=\s*\{[^}]*?)features\s*=\s*\[\s*"bundled"\s*\]\s*,?\s*', r"\1", toml)
    if patched == toml and re.search(r'rusqlite[^\n]*"bundled"', toml):
        raise SystemExit("could not remove rusqlite's `bundled` feature from the copy")
    write_if_changed(toml_path, patched.encode())
    GENERATED.discard("icons/icon.ico")
    # (2) a placeholder icon.ico when the crate has none (it has one from T27a on).
    if not os.path.exists(os.path.join(CRATE, "icons", "icon.ico")):
        GENERATED.add("icons/icon.ico")
        write_if_changed(os.path.join(COPY, "icons", "icon.ico"), placeholder_ico())
    # (3) a stub llvm-rc: answers the probe and writes an empty output file.
    stub = os.path.join(WORK, "bin", "llvm-rc")
    write_if_changed(stub, b"""#!/bin/sh
# Stub for the portability check (I28): no Windows resource is linked by `cargo check`.
for a in "$@"; do
  if [ "$a" = "/?" ]; then echo "OVERVIEW: Resource Converter (portability stub) /no-preprocess"; exit 0; fi
done
out=""; prev=""
for a in "$@"; do
  if [ "$prev" = "/fo" ]; then out="$a"; fi
  prev="$a"
done
[ -n "$out" ] && : > "$out"
exit 0
""")
    os.chmod(stub, 0o755)
    # tauri.conf.json's frontendDist (`../dist`) must exist for generate_context!.
    conf = read_json(os.path.join(COPY, "tauri.conf.json"))
    dist = conf.get("build", {}).get("frontendDist")
    if isinstance(dist, str) and not dist.startswith("http"):
        d = os.path.normpath(os.path.join(COPY, dist))
        write_if_changed(os.path.join(d, "index.html"), b"<!doctype html><title>portability</title>\n")


def target_installed():
    r = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True)
    return r.returncode == 0 and TARGET in r.stdout.split()


def own_work_dir():
    """WORK puts a stub on PATH and holds a build: refuse it unless it is ours, private and no symlink."""
    import stat
    if not os.path.lexists(WORK):
        os.makedirs(WORK, mode=0o700)
    st = os.lstat(WORK)
    if stat.S_ISLNK(st.st_mode) or not stat.S_ISDIR(st.st_mode):
        return "%s is not a plain folder" % WORK
    if st.st_uid != os.getuid() or st.st_mode & 0o022:
        return "%s is not owned by this user or is writable by others" % WORK
    return None


def compile_count():
    err = own_work_dir()
    if err:
        return None, err
    sync_copy()
    apply_i28_changes()
    env = dict(os.environ)
    env["PATH"] = os.path.join(WORK, "bin") + os.pathsep + env.get("PATH", "")
    env["CARGO_TARGET_DIR"] = TARGET_DIR
    env.pop("RC", None)
    cmd = ["cargo", "check", "--target", TARGET, "--message-format=json",
           "--manifest-path", os.path.join(COPY, "Cargo.toml")]
    if with_tests:
        cmd.append("--all-targets")
    r = subprocess.run(cmd, capture_output=True, text=True, env=env)
    errors = set()
    other = []
    for line in r.stdout.splitlines():
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if m.get("reason") != "compiler-message":
            continue
        msg = m.get("message", {})
        if msg.get("level") != "error":
            continue
        spans = [s for s in msg.get("spans", []) if s.get("is_primary")]
        span = spans[0] if spans else None
        code = (msg.get("code") or {}).get("code") or ""
        if span and span.get("file_name", "").startswith("src/"):
            errors.add((code, span["file_name"], span["line_start"], span["column_start"], msg.get("message", "")))
        elif span or code:
            other.append(msg.get("message", ""))
    with open(os.path.join(WORK, "last-check.txt"), "w", encoding="utf-8") as f:
        for e in sorted(errors):
            f.write("%s\t%s:%d:%d\t%s\n" % e)
    if r.returncode != 0 and not errors:
        # Nothing counted but cargo failed: the check did not reach src/ (or only tests/ fails). Never a 0.
        tail = "\n".join(r.stderr.strip().splitlines()[-15:])
        return None, "cargo check failed before reaching src/ (%d other errors):\n%s" % (len(other), tail)
    files = {}
    for e in errors:
        files[e[1]] = files.get(e[1], 0) + 1
    return (len(errors), files), None


# ---------------------------------------------------------------- main
def main():
    result = {"check": "portability"}
    problems = []
    notes = []
    baseline_path = os.path.join(REPO, BASELINE_REL)
    allow_path = os.path.join(REPO, ALLOWLIST_REL)

    t0 = time.time()
    counts = lint()
    lint_s = time.time() - t0

    if generate:
        allow = {f: dict(sorted(p.items())) for f, p in sorted(counts.items()) if not f.startswith(PLATFORM_PREFIX)}
        with open(allow_path, "w", encoding="utf-8") as f:
            json.dump(allow, f, indent=2, sort_keys=True)
            f.write("\n")
        log("allowlist written: %d files, %d hits" % (len(allow), sum(sum(p.values()) for p in allow.values())))

    baseline = read_json(baseline_path)
    allow = read_json(allow_path)
    base_n = int(baseline["windowsErrors"])
    result["baseline"] = base_n

    # Lint against the allowlist.
    lint_new = []
    for f, pats in sorted(counts.items()):
        if f.startswith(PLATFORM_PREFIX):
            continue
        for p, n in sorted(pats.items()):
            allowed = allow.get(f, {}).get(p, 0)
            if n > allowed:
                lint_new.append({"file": f, "pattern": p, "count": n, "allowed": allowed})
    shrinkable = []
    for f, pats in sorted(allow.items()):
        for p, n in sorted(pats.items()):
            have = counts.get(f, {}).get(p, 0)
            if have < n:
                shrinkable.append("%s %s %d->%d" % (f, p, n, have))
    if lint_new:
        problems.append("lint: Unix-only API outside the allowlist")
    if shrinkable:
        notes.append("ratchet: allowlist can shrink (%d entries): %s" % (len(shrinkable), "; ".join(shrinkable[:10])))

    # Neither file may be raised against HEAD.
    raised = []
    head_base = head_json(BASELINE_REL)
    if head_base is not None and base_n > int(head_base.get("windowsErrors", base_n)):
        raised.append("windowsErrors %d > HEAD %d" % (base_n, head_base["windowsErrors"]))
    head_allow = head_json(ALLOWLIST_REL)
    if head_allow is not None:
        for f, pats in sorted(allow.items()):
            for p, n in sorted(pats.items()):
                h = head_allow.get(f, {}).get(p)
                if h is None or n > h:
                    raised.append("allowlist %s %s %d > HEAD %s" % (f, p, n, h if h is not None else "absent"))
    if raised:
        problems.append("ratchet raised against HEAD: " + "; ".join(raised))

    # Compile count.
    t1 = time.time()
    if not target_installed():
        problems.append("missing Rust target: run `rustup target add %s`" % TARGET)
        n = None
    else:
        res, err = compile_count()
        if err:
            problems.append(err)
            n = None
        else:
            n, per_file = res
            log("windows errors per file: " + json.dumps(dict(sorted(per_file.items()))))
    compile_s = time.time() - t1

    result["windowsErrors"] = n
    if n is not None and n > base_n:
        problems.append("windowsErrors %d > baseline %d" % (n, base_n))
    if n is not None and n < base_n:
        notes.append("ratchet: lower windowsErrors to %d" % n)
    result["lintNew"] = lint_new
    result["lintSeconds"] = round(lint_s, 2)
    result["compileSeconds"] = round(compile_s, 1)
    if not with_tests:
        result["noTests"] = True
    if notes:
        result["notes"] = notes
    if problems:
        result["problems"] = problems
    result["ok"] = not problems
    for p in problems:
        log("FAIL: " + p)
    for x in notes:
        log(x)
    print(json.dumps(result))
    return 0 if result["ok"] else 1


sys.exit(main())
PY
