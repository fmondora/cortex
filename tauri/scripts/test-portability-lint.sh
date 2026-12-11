#!/bin/zsh
# Review fixes S5/S6 (T24–T26) and S8/S9 (T27): the portability lint and ratchet on fixtures in /tmp only
# (/tmp/cortex-portability-lint). `portability.sh --lint-only` (no compile count) lints a fixture tree
# (CORTEX_PORTABILITY_SRC) against the real allowlist: every hit below must be reported, every decoy must not.
# Then the base resolution: CI with no resolvable base fails; an all-zero `before` falls back. Then (round 2,
# M1/M2) the ratchet on a fixture git repo: raises in any commit of the range, a weakened or renamed pattern.
# Final line: {"smoke":"ok","bypassesCaught":N,"decoysIgnored":true,"ciWithoutBase":"fails","ratchetCases":N}.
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
# T29b H2: Unix program paths, `:` as a PATH separator, `HOME` by name.
cat > $W/src/a/unix_paths.rs <<'RS'
fn i() { let _ = std::process::Command::new("/usr/bin/git"); let _ = ("/bin/ps", "/usr/bin/open"); }
fn j(p: &str) -> Vec<&str> { p.split(':').collect() }
fn k() { let _ = std::env::var("HOME"); let _ = std::env::var_os( "HOME" ); }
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
// "/usr/bin/git" and std::env::var("HOME") in a comment; split(':') too.
fn l(p: &str) -> usize { p.split(';').count() + p.split(":").count() + std::env::var("HOMEDIR").map_or(0, |_| 1) }
const P: &str = "/usr/local/bin/x";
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
    ("unix_paths.rs", "/usr/bin/ literal"): 2, ("unix_paths.rs", "/bin/ literal"): 1,
    ("unix_paths.rs", "split(':')"): 1, ("unix_paths.rs", "var(HOME)"): 2,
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

# Round 2 (M1, M2): the ratchet on a throw-away repo in /tmp. c0 = «main» without the ratchet files, c1 adds
# them, then one commit per case. Every raise must fail with CI=true in each base mode (the pushed `before`, an
# all-zero `before`, a pull request into a base without the files); the clean cases must pass.
R=$W/repo
ratchet_cases=0
git_() { git -C $R -c user.name=fixture -c user.email=fixture@invalid -c commit.gpgsign=false "$@" > /dev/null 2>&1 }
new_repo() {
  rm -rf $R && mkdir -p $R/tauri/scripts $R/tauri/src-tauri/src && git_ init -q -b main
  cp scripts/portability.sh $R/tauri/scripts/portability.sh
  print -r -- 'fn a() {}' > $R/tauri/src-tauri/src/a.rs
  git_ add -A && git_ commit -qm c0 && C0=$(git -C $R rev-parse HEAD)
  git_ update-ref refs/remotes/origin/main $C0
  print -r -- '{ "windowsErrors": 0 }' > $R/tauri/portability-baseline.json
  print -r -- '{ "tauri/src-tauri/src/a.rs": { "libc::": 1 } }' > $R/tauri/portability-allowlist.json
  print -r -- 'fn a() { let _ = unsafe { libc::getpid() }; }' > $R/tauri/src-tauri/src/a.rs
  git_ add -A && git_ commit -qm c1 && C1=$(git -C $R rev-parse HEAD)
}
run_ci() { # base → exit code of the ratchet
  CI=true CORTEX_PORTABILITY_BASE=$1 CORTEX_PORTABILITY_DIR=$W/work-repo zsh $R/tauri/scripts/portability.sh --lint-only > $W/ratchet.out 2> $W/ratchet.err
}
expect() { # fail|pass label
  local want=$1 label=$2
  for mode in before zero pr; do
    case $mode in
      before) base=$C1 ;;
      zero) base=0000000000000000000000000000000000000000 ;;
      pr) base=$C0 ;;
    esac
    run_ci $base; code=$?
    if [[ $want == fail && $code == 0 ]]; then no "ratchet: $label passed with base $mode: $(cat $W/ratchet.out)"; fi
    if [[ $want == fail ]] && ! grep -Eq 'ratchet raised|earlier script' $W/ratchet.out; then
      no "ratchet: $label failed for another reason with base $mode: $(cat $W/ratchet.out) $(tail -3 $W/ratchet.err)"
    fi
    if [[ $want == pass && $code != 0 ]]; then no "ratchet: $label failed with base $mode: $(cat $W/ratchet.out)"; fi
    ratchet_cases=$((ratchet_cases + 1))
  done
}
mkdir -p $W/work-repo && chmod 700 $W/work-repo
# 1. windowsErrors raised at the tip.
new_repo
print -r -- '{ "windowsErrors": 1 }' > $R/tauri/portability-baseline.json
git_ commit -qam raise; expect fail "windowsErrors raised"
# 2. Raised in one commit, lowered back in the next: the raise in the middle still fails.
print -r -- '{ "windowsErrors": 0 }' > $R/tauri/portability-baseline.json
git_ commit -qam lower; expect fail "a raise in the middle of the range"
# 3. An allowlist entry raised (with the hit to match).
new_repo
print -r -- '{ "tauri/src-tauri/src/a.rs": { "libc::": 2 } }' > $R/tauri/portability-allowlist.json
print -r -- 'fn a() { let _ = unsafe { libc::getpid() }; let _ = unsafe { libc::getuid() }; }' > $R/tauri/src-tauri/src/a.rs
git_ commit -qam allow; expect fail "allowlist raised"
# 4. M2: the commit weakens the pattern's regex and adds a hit: its own lint is blind, the earlier one is not.
new_repo
sed -i '' 's|"libc::": r"\\blibc::",|"libc::": r"\\bnever-matches::",|' $R/tauri/scripts/portability.sh
grep -q 'never-matches' $R/tauri/scripts/portability.sh || no "fixture: the regex was not weakened"
print -r -- 'fn a() { let _ = unsafe { libc::getpid() }; let _ = unsafe { libc::getuid() }; }' > $R/tauri/src-tauri/src/a.rs
git_ commit -qam weaken; expect fail "a weakened regex"
# 5. M2: a pattern renamed (same regex, new name): the base name disappears.
new_repo
sed -i '' 's|"libc::": r"|"libc-calls": r"|' $R/tauri/scripts/portability.sh
print -r -- '{ "tauri/src-tauri/src/a.rs": { "libc-calls": 1 } }' > $R/tauri/portability-allowlist.json
git_ commit -qam rename; expect fail "a renamed pattern"
# 6. Clean: a lowered allowlist and an unrelated change pass; so does the commit that adds the files.
new_repo
print -r -- '{}' > $R/tauri/portability-allowlist.json
print -r -- 'fn a() {}' > $R/tauri/src-tauri/src/a.rs
git_ commit -qam clean; expect pass "a lowered allowlist"
new_repo
git_ reset -q --hard $C1
CI=true CORTEX_PORTABILITY_BASE=$C0 CORTEX_PORTABILITY_DIR=$W/work-repo zsh $R/tauri/scripts/portability.sh --lint-only > $W/ratchet.out 2>&1 \
  || no "ratchet: the commit that adds the files failed: $(cat $W/ratchet.out)"
echo "portability ratchet: $ratchet_cases base/case runs on a fixture repo (raises fail in every base mode)"

(( fail == 0 )) && echo "{\"smoke\":\"ok\",\"bypassesCaught\":$caught,\"decoysIgnored\":true,\"ciWithoutBase\":\"fails\",\"ratchetCases\":$ratchet_cases}"
exit $fail
