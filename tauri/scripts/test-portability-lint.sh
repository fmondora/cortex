#!/bin/zsh
# Review fixes S5/S6 (T24–T26) and S8/S9 (T27): the portability lint and ratchet on fixtures in /tmp only
# (/tmp/cortex-portability-lint). `portability.sh --lint-only` (no compile count) lints a fixture tree
# (CORTEX_PORTABILITY_SRC) against the real allowlist: every hit below must be reported, every decoy must not.
# Then the base resolution: CI with no resolvable base fails; an all-zero `before` falls back.
# Final line: {"smoke":"ok","bypassesCaught":N,"decoysIgnored":true,"ciWithoutBase":"fails"}.
set -u
cd "${0:A:h}/.."
W=/tmp/cortex-portability-lint
rm -rf $W && mkdir -p $W/src/a $W/work && chmod 700 $W/work
fail=0
no() { echo "  FAILED: $*"; fail=1 }

# Each file: what must be counted (the reviewers' bypasses and the new patterns).
cat > $W/src/a/comment_prefix.rs <<'RS'
/* x */ use std::os::unix::fs::PermissionsExt;
RS
cat > $W/src/a/multi_line_use.rs <<'RS'
use std::os::{
    unix::io::AsRawFd,
};
RS
cat > $W/src/a/star_line.rs <<'RS'
fn f(p: &mut i32) {
    *p = unsafe { libc::getuid() } as i32;
}
RS
cat > $W/src/a/new_patterns.rs <<'RS'
use std::os::fd::OwnedFd;
use nix::unistd::Pid;
use rustix::process::getpid;
use windows_sys::Win32::Foundation::HANDLE;
use std::os::windows::process::CommandExt as _;
#[cfg(unix)]
fn a() {}
#[cfg(all(test, target_os = "macos"))]
fn b() {}
#[cfg_attr(windows, allow(dead_code))]
fn c() {}
fn d() -> bool { cfg!(target_family = "unix") }
RS
# Decoys: comments (line, block, nested, doc), strings that only look like comments, lifetimes, non-platform cfgs.
cat > $W/src/a/decoys.rs <<'RS'
// use std::os::unix::fs::PermissionsExt;
/* libc::getuid() /* nested: std::os::unix */ still a comment: libc::kill */
/// Docs mention libc:: and #[cfg(unix)].
fn e<'a>(s: &'a str) -> &'a str { let _c = '/'; s }
#[cfg(test)]
#[cfg(debug_assertions)]
#[cfg(feature = "x")]
fn g() -> bool { cfg!(debug_assertions) }
const URL: &str = "https://example.invalid/*not a comment*/";
RS
# After a string that contains `//` the code must still be seen.
cat > $W/src/a/after_string.rs <<'RS'
const U: &str = "http://x"; fn h() { let _ = libc::getpid(); }
RS

out=$(CORTEX_PORTABILITY_SRC=$W/src CORTEX_PORTABILITY_DIR=$W/work CI= zsh scripts/portability.sh --lint-only 2>/dev/null)
/usr/bin/python3 -I - "$out" <<'PY' || no "lint counts"
import json, sys
r = json.loads(sys.argv[1])
got = {(x["file"].rsplit("/", 1)[-1], x["pattern"]): x["count"] for x in r["lintNew"]}
want = {
    ("comment_prefix.rs", "std::os::unix"): 1, ("comment_prefix.rs", "PermissionsExt"): 1,
    ("multi_line_use.rs", "std::os::unix"): 1, ("multi_line_use.rs", "RawFd"): 1,
    ("star_line.rs", "libc::"): 1,
    ("new_patterns.rs", "std::os::fd"): 1, ("new_patterns.rs", "RawFd"): 1, ("new_patterns.rs", "nix::"): 1,
    ("new_patterns.rs", "rustix::"): 1, ("new_patterns.rs", "windows_sys"): 1,
    ("new_patterns.rs", "std::os::windows"): 1, ("new_patterns.rs", "CommandExt"): 1,
    ("new_patterns.rs", "cfg(platform)"): 3, ("new_patterns.rs", "cfg!(platform)"): 1,
    ("after_string.rs", "libc::"): 1,
}
bad = []
for k, v in want.items():
    if got.get(k) != v:
        bad.append("%s %s: got %s, want %d" % (k[0], k[1], got.get(k), v))
for k in got:
    if k not in want:
        bad.append("unexpected %s %s = %d" % (k[0], k[1], got[k]))
for b in bad:
    print("  " + b)
print("bypasses caught: %d" % sum(1 for k in want if got.get(k) == want[k]))
sys.exit(1 if bad else 0)
PY
caught=$(print -r -- "$out" | /usr/bin/python3 -I -c 'import json,sys; print(len(json.load(sys.stdin)["lintNew"]))')

# The base: in CI a base that does not resolve fails; an all-zero `before` falls back to merge-base/HEAD~1.
ci_bad=$(CORTEX_PORTABILITY_BASE=0123456789abcdef0123456789abcdef01234567 CI=true CORTEX_PORTABILITY_DIR=$W/work zsh scripts/portability.sh --lint-only 2>/dev/null)
code=$?
[[ $code != 0 ]] || no "CI with an unresolvable base passed"
print -r -- "$ci_bad" | grep -q 'not a commit here' || no "CI base failure not named: $ci_bad"
zero=$(CORTEX_PORTABILITY_BASE=0000000000000000000000000000000000000000 CI=true CORTEX_PORTABILITY_DIR=$W/work zsh scripts/portability.sh --lint-only 2>/dev/null)
print -r -- "$zero" | grep -Eq '"from": "(merge-base origin/main|HEAD~1)"' || no "all-zero before did not fall back: $zero"
head=$(CORTEX_PORTABILITY_BASE= CI= CORTEX_PORTABILITY_DIR=$W/work zsh scripts/portability.sh --lint-only 2>/dev/null)
print -r -- "$head" | grep -q '"from": "HEAD"' || no "local run is not against HEAD: $head"
echo "portability lint: $caught hits on the fixtures, decoys ignored; CI without a base fails, all-zero falls back"

(( fail == 0 )) && echo "{\"smoke\":\"ok\",\"bypassesCaught\":$caught,\"decoysIgnored\":true,\"ciWithoutBase\":\"fails\"}"
exit $fail
