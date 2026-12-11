#!/bin/zsh
# T25b smoke: the release logic without GitHub, a tag or a network. /tmp only (/tmp/cortex-t25b).
# Runs scripts/release-preflight.sh on fixture tauri.conf.json / Cargo.toml: a matching tag passes, a tag that
# differs from either file fails naming the three values; each secret combination (none, signing only, signing +
# notarization, all, plus notarization without signing and updater without Apple) gives the expected decision,
# overlay and labels; `latest` writes latest.json only for a signed build with the updater. Review fixes: the
# updater key without Apple secrets gives no updater at all (no overlay, no updater artifact: S3); the overlay
# never asks the build for updater artifacts (S4); endpoint and download URLs come from one REPOSITORY (N8).
# Fake secret values
# (SENTINEL-…) sit in the environment of every run and must appear in no output and no written file. Then both
# workflows are parsed (python3 + PyYAML) and checked: triggers, permissions, actions pinned to a commit SHA,
# secrets only in `env:`, no `set -x` or env dump, cleanup in `always()`. actionlint runs only if installed.
# The committed tauri.conf.json must stay inert (no plugins.updater, no createUpdaterArtifacts).
set -u
cd "${0:A:h}/.."
PRE=scripts/release-preflight.sh
W=/tmp/cortex-t25b
rm -rf $W && mkdir -p $W/fx $W/runs
fail=0
no() { echo "  FAILED: $*"; fail=1 }

# The fake secrets: present in the environment of every run, never passed as arguments.
SALT=$RANDOM$RANDOM
SECRETS=(APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_API_ISSUER APPLE_API_KEY
  APPLE_API_KEY_P8 TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD)
for s in $SECRETS; do export $s="SENTINEL-$s-$SALT"; done
PUB="dW50cnVzdGVkIGZha2UgcHVibGljIGtleSBmb3IgdGhlIHNtb2tl"

fixture() { # <conf version> <cargo version>
  print -r -- "{\"productName\": \"Cortex Tauri\", \"version\": \"$1\", \"identifier\": \"x.y\"}" > $W/fx/tauri.conf.json
  cat > $W/fx/Cargo.toml <<TOML
[package]
name = "cortex-tauri"
version = "$2"
edition = "2021"

[dependencies]
tauri = { version = "2", features = [] }
serde = { version = "1" }
TOML
}

# run <name> <tag> [HAS_X…] : one preflight run with only the named secrets present.
run() {
  local name=$1 tag=$2; shift 2
  local d=$W/runs/$name; mkdir -p $d
  local -a has=(); local s
  for s in APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_API_ISSUER APPLE_API_KEY \
    APPLE_API_KEY_P8 TAURI_SIGNING_PRIVATE_KEY; do
    if (( ${@[(Ie)$s]} )); then has+=(HAS_$s=true); else has+=(HAS_$s=false); fi
  done
  local pub=""; (( ${@[(Ie)PUBKEY]} )) && pub=$PUB
  env TAG=$tag REPOSITORY=${REPO_UNDER_TEST-fmondora/cortex} TAURI_CONF=$W/fx/tauri.conf.json CARGO_TOML=$W/fx/Cargo.toml TAURI_UPDATER_PUBKEY=$pub \
    GITHUB_OUTPUT=$d/github-output $has zsh $PRE check $d/out > $d/stdout 2> $d/stderr
  print -r -- $? > $d/code
}
code() { cat $W/runs/$1/code }
field() { /usr/bin/python3 -I -c 'import json,sys; v=json.load(open(sys.argv[1]))[sys.argv[2]]; print(str(v).lower() if isinstance(v,bool) else v)' $W/runs/$1/out/decision.json $2 }
overlay() { /usr/bin/python3 -I -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1])), sort_keys=True))' $W/runs/$1/out/overlay.json }

# 1. Versions.
fixture 0.1.1 0.1.1
run match v0.1.1
[[ $(code match) == 0 ]] || no "matching tag: exit $(code match) ($(cat $W/runs/match/stderr))"
run tag-differs v0.1.2
[[ $(code tag-differs) != 0 ]] || no "tag ≠ versions passed"
grep -q 'tag v0.1.2, tauri.conf.json 0.1.1, Cargo.toml 0.1.1' $W/runs/tag-differs/stderr || no "tag mismatch not named: $(cat $W/runs/tag-differs/stderr)"
run bad-tag 0.1.1
[[ $(code bad-tag) != 0 ]] || no "a tag without v passed"
fixture 0.1.1 0.1.0
run cargo-differs v0.1.1
[[ $(code cargo-differs) != 0 ]] || no "Cargo.toml ≠ tag passed"
grep -q 'tag v0.1.1, tauri.conf.json 0.1.1, Cargo.toml 0.1.0' $W/runs/cargo-differs/stderr || no "Cargo mismatch not named: $(cat $W/runs/cargo-differs/stderr)"
fixture 0.2.0 0.1.1
run conf-differs v0.1.1
[[ $(code conf-differs) != 0 ]] || no "tauri.conf.json ≠ tag passed"
grep -q 'tauri.conf.json 0.2.0' $W/runs/conf-differs/stderr || no "conf mismatch not named"
[[ -e $W/runs/tag-differs/out/decision.json || -e $W/runs/cargo-differs/out/decision.json ]] && no "a failed preflight wrote a decision"
REPO_UNDER_TEST="" run no-repo v0.1.1
[[ $(code no-repo) != 0 ]] || no "a run without REPOSITORY passed"
grep -q "REPOSITORY must be owner/name" $W/runs/no-repo/stderr || no "missing REPOSITORY not named"
echo "release: versions: match ok, tag/conf/Cargo mismatches refused, REPOSITORY required"

# 2. Secret combinations.
fixture 0.1.1 0.1.1
SIGN=(APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY)
NOTARY=(APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_P8)
run none v0.1.1
run sign-only v0.1.1 $SIGN
run sign-notary v0.1.1 $SIGN $NOTARY
run all v0.1.1 $SIGN $NOTARY TAURI_SIGNING_PRIVATE_KEY PUBKEY
run notary-no-sign v0.1.1 $NOTARY
run updater-only v0.1.1 TAURI_SIGNING_PRIVATE_KEY PUBKEY
run key-no-pubkey v0.1.1 $SIGN $NOTARY TAURI_SIGNING_PRIVATE_KEY
run partial-sign v0.1.1 APPLE_CERTIFICATE APPLE_SIGNING_IDENTITY

# name sign notarize updater unsigned latestJson artifact overlay-has-updater
expect() {
  local n=$1
  [[ $(code $n) == 0 ]] || { no "$n: exit $(code $n)"; return }
  local got="$(field $n sign) $(field $n notarize) $(field $n updater) $(field $n unsigned) $(field $n latestJson) $(field $n artifact)"
  [[ $got == "$2 $3 $4 $5 $6 $7" ]] || no "$n: got «$got», want «$2 $3 $4 $5 $6 $7»"
  local o=$(overlay $n)
  if [[ $8 == yes ]]; then
    [[ $o == "{\"bundle\": {\"createUpdaterArtifacts\": false}, \"plugins\": {\"updater\": {\"endpoints\": [\"https://github.com/fmondora/cortex/releases/latest/download/latest.json\"], \"pubkey\": \"$PUB\"}}}" ]] || no "$n: overlay $o"
  else
    [[ $o == '{}' ]] || no "$n: overlay should be empty, is $o"
  fi
  if [[ $5 == true ]]; then
    [[ $(head -1 $W/runs/$n/out/notes.md) == 'Unsigned build: not for distribution.' ]] || no "$n: notes do not start with the unsigned line"
    [[ $(field $n prerelease) == true ]] || no "$n: not a prerelease"
  else
    grep -q 'Unsigned' $W/runs/$n/out/notes.md && no "$n: a signed build says unsigned"
    [[ $(field $n prerelease) == false ]] || no "$n: signed build marked prerelease"
  fi
  grep -qx "artifact=$7" $W/runs/$n/github-output || no "$n: step output artifact missing"
  grep -qx "latestJson=$6" $W/runs/$n/github-output || no "$n: step output latestJson missing"
}
U=Cortex-0.1.1-universal-UNSIGNED.zip
S=Cortex-0.1.1-universal.zip
expect none           false false false true  false $U no
expect sign-only      true  false false true  false $U no
expect sign-notary    true  true  false false false $S no
expect all            true  true  true  false true  $S yes
expect notary-no-sign false false false true  false $U no
expect updater-only   false false false true  false $U no
expect key-no-pubkey  true  true  false false false $S no
expect partial-sign   false false false true  false $U no
# S3: the updater key with no (or partial) Apple secrets: no updater artifact either.
for n in updater-only none sign-only; do
  [[ $(field $n updaterArtifact) == None ]] || no "$n: an unsigned build names an updater artifact"
done
[[ $(field all updaterArtifact) == Cortex-0.1.1-universal.app.tar.gz ]] || no "all: updater artifact name"
# N8: another repository moves the endpoint and the download URLs together.
REPO_UNDER_TEST=someone/fork run fork v0.1.1 $SIGN $NOTARY TAURI_SIGNING_PRIVATE_KEY PUBKEY
[[ $(field fork endpoint) == https://github.com/someone/fork/releases/latest/download/latest.json ]] || no "fork: endpoint $(field fork endpoint)"
echo "release: secret combinations: none, signing only, signing + notarization, all (+4 edge cases) as expected; updater key without Apple → no updater"

# 3. latest.json: only for the signed build with the updater.
print -r -- "SIGNATURE-OF-THE-SMOKE" > $W/fake.sig
zsh $PRE latest $W/runs/all/out $W/fake.sig > $W/latest.out 2>&1 \
  || no "latest for the full build failed: $(cat $W/latest.out)"
/usr/bin/python3 -I - $W/runs/all/out/latest.json <<'PY' || no "latest.json content"
import json, sys
d = json.load(open(sys.argv[1]))
assert d["version"] == "0.1.1", d
p = d["platforms"]
assert set(p) >= {"darwin-aarch64", "darwin-x86_64"}, p
for v in p.values():
    assert v["signature"] == "SIGNATURE-OF-THE-SMOKE", v
    assert v["url"] == "https://github.com/fmondora/cortex/releases/download/v0.1.1/Cortex-0.1.1-universal.app.tar.gz", v
PY
for n in none sign-notary updater-only; do
  zsh $PRE latest $W/runs/$n/out $W/fake.sig > $W/latest-$n.out 2>&1 && no "latest.json written for $n"
  [[ -e $W/runs/$n/out/latest.json ]] && no "$n has a latest.json"
done
zsh $PRE latest $W/runs/fork/out $W/fake.sig > $W/latest-fork.out 2>&1 || no "latest for the fork failed"
grep -q '"url": "https://github.com/someone/fork/releases/download/v0.1.1/Cortex-0.1.1-universal.app.tar.gz"' $W/runs/fork/out/latest.json || no "fork: latest.json URL not from REPOSITORY"
echo "release: latest.json only for the signed build with the updater; its URLs and the endpoint from one REPOSITORY"

# 4. No secret value anywhere: stdout, stderr, step outputs, written files.
if grep -rl "SENTINEL-" $W/runs $W/latest*.out > $W/leaks 2>/dev/null; then no "secret values leaked into: $(tr '\n' ' ' < $W/leaks)"; fi
grep -q "SENTINEL-" $PRE && no "the script names a sentinel"
echo "release: no SENTINEL value in $(find $W/runs -type f | wc -l | tr -d ' ') output files"

# 5. The workflows.
PY=""
for p in python3.12 python3 /usr/bin/python3; do command -v $p > /dev/null && $p -c 'import yaml' 2>/dev/null && { PY=$p; break } done
if [[ -z $PY ]]; then
  no "no python3 with PyYAML: the workflows were not parsed"
else
  $PY -I - ../.github/workflows/release.yml ../.github/workflows/ci.yml <<'PY' || no "workflow checks"
import json, os, re, sys, yaml
bad = []
def chk(c, m):
    if not c: bad.append(m)
def on(d): return d.get("on", d.get(True))
def steps(d): return [s for j in d["jobs"].values() for s in j["steps"]]
def runs(d): return "\n".join(s.get("run", "") for s in steps(d))
rel, ci = (yaml.safe_load(open(p)) for p in sys.argv[1:3])
raw = {p: open(p).read() for p in sys.argv[1:3]}
for p, d in zip(sys.argv[1:3], (rel, ci)):
    for s in steps(d):
        if "uses" in s:
            chk(re.fullmatch(r"[\w.-]+/[\w.-]+@[0-9a-f]{40}", s["uses"]), f"{p}: not pinned to a SHA: {s['uses']}")
    for line in raw[p].splitlines():
        if "uses:" in line:
            chk(re.search(r"@[0-9a-f]{40} # v\d+\.\d+\.\d+$", line), f"{p}: no version comment: {line.strip()}")
    r = runs(d)
    chk("${{ secrets." not in r, f"{p}: a secret inside a run script")
    chk(not re.search(r"set -[a-z]*x", r), f"{p}: set -x")
    chk(not re.search(r"^\s*(env|printenv|export -p|set)\s*$", r, re.M), f"{p}: environment dump")
    chk(not re.search(r"echo[^\n]*\$\{?(APPLE_|TAURI_SIGNING|IN_)", r), f"{p}: a secret echoed")
# release.yml
chk(on(rel)["push"]["tags"] == ["v*"], "release: trigger is not push of v* tags")
chk(rel.get("permissions") == {}, "release: workflow-level permissions must be empty")
# Round-2 H1: three jobs on three runners; code of the build never shares a runner with a secret.
jobs = rel["jobs"]
chk(sorted(jobs) == ["build", "publish", "sign"], f"release: jobs must be build, sign, publish: {sorted(jobs)}")
bj, sj, pj = (jobs.get(k, {"steps": []}) for k in ("build", "sign", "publish"))
for k in ("build", "sign", "publish"):
    chk(jobs.get(k, {}).get("runs-on") == "macos-latest", f"release: {k} not macos-latest")
chk(bj.get("permissions") == {"contents": "read"}, "release: build permissions must be contents: read")
chk(sj.get("permissions") == {}, "release: sign must have no token permissions")
chk(pj.get("permissions") == {"contents": "write"}, "release: publish permissions must be contents: write only")
chk(sj.get("needs") == "build" and sj.get("if") == "needs.build.outputs.sign == 'true'", "release: sign does not follow build or is not gated on sign")
chk(sorted(pj.get("needs", [])) == ["build", "sign"], "release: publish does not follow build and sign")
def secret_values(job):
    out = []
    for s_ in job["steps"]:
        for v in s_.get("env", {}).values():
            for m in re.finditer(r"secrets\.([A-Z0-9_]+)", str(v)):
                if not re.search(r"secrets\.%s != ''" % m.group(1), str(v)):
                    out.append(m.group(1))
    return out
chk(secret_values(bj) == [], f"release: the build job sees secret values: {secret_values(bj)}")
chk(secret_values(pj) == [], f"release: the publish job sees secret values: {secret_values(pj)}")
chk("secrets." not in json.dumps(pj), "release: publish references a secret")
st = bj["steps"]
names = [s_.get("name", s_.get("uses", "")) for s_ in st]
pre = next(s_ for s_ in st if s_.get("id") == "pre")
for k, v in pre["env"].items():
    if k.startswith("HAS_"):
        chk(v == "${{ secrets.%s != '' }}" % k[4:], f"release: {k} is not a presence boolean")
chk("release-preflight.sh check" in pre["run"], "release: preflight not called")
build = next(s_ for s_ in st if "tauri -- build" in s_.get("run", ""))
chk(names.index(pre.get("name")) < st.index(build), "release: build before preflight")
chk("--target universal-apple-darwin --bundles app" in build["run"], "release: not a universal .app build")
chk('--config "$OUT/overlay.json"' in build["run"], "release: overlay not passed")
chk("env" not in build and "APPLE_" not in build["run"], "release: the build step gets signing material")
for c in ("tsc --noEmit", "npm test", "cargo test"):
    i = next((k for k, s_ in enumerate(st) if c in s_.get("run", "")), None)
    chk(i is not None and i < st.index(build), f"release: {c} does not run before the build")
chk(any("actions/upload-artifact@" in s_.get("uses", "") for s_ in st), "release: build does not upload the .app")
cache = next(s_ for s_ in st if "actions/cache@" in s_.get("uses", ""))
chk("target" not in cache["with"]["path"], "release: target/ restored from the cache")
chk("rustup target add aarch64-apple-darwin x86_64-apple-darwin" in runs(rel), "release: Rust targets not added")
# sign: no code of the repo or of the build; only Apple's tools, tar and the pinned signer.
ss = sj["steps"]
srun = "\n".join(s_.get("run", "") for s_ in ss)
for bad_cmd in ("npm run", "npm test", "npx ", "cargo", "vite", "tsc", "zsh tauri/", "sh tauri/", "bash tauri/"):
    chk(bad_cmd not in srun, f"release: sign runs {bad_cmd.strip()}")
chk(re.findall(r"npm ci[^\n]*", srun) == ["npm ci --ignore-scripts --no-audit --no-fund"], "release: sign installs more than the signer with --ignore-scripts")
for co in (s_ for s_ in ss if "actions/checkout@" in s_.get("uses", "")):
    chk(co.get("with", {}).get("sparse-checkout") == "tauri/package-lock.json", "release: sign checks out more than the lockfile")
sign = next(s_ for s_ in ss if "create-keychain" in s_.get("run", ""))
chk(sign.get("if") == "needs.build.outputs.sign == 'true'", "release: keychain step not gated on sign")
chk("umask 077" in sign["run"], "release: keychain step without umask 077")
chk(" -A " not in sign["run"] and "-T /usr/bin/codesign" in sign["run"], "release: the imported key is open to every app")
cs = next(s_ for s_ in ss if "codesign --force --options runtime --timestamp" in s_.get("run", ""))
chk(ss.index(cs) > ss.index(sign), "release: codesign before the keychain")
p8 = next(s_ for s_ in ss if "cortex-notary.p8" in s_.get("run", "") and "printf" in s_.get("run", ""))
chk(p8.get("if") == "needs.build.outputs.notarize == 'true'", "release: .p8 step not gated on notarize")
nt = next(s_ for s_ in ss if "notarytool submit" in s_.get("run", ""))
chk("--wait" in nt["run"] and "stapler staple" in nt["run"] and nt.get("if") == "needs.build.outputs.notarize == 'true'", "release: notarize/staple not wired")
key_steps = [(j, s_) for j, jb in jobs.items() for s_ in jb["steps"] if any("secrets.TAURI_SIGNING_PRIVATE_KEY" in str(v) and "!=" not in str(v) for v in s_.get("env", {}).values())]
chk(len(key_steps) == 1 and key_steps[0][0] == "sign", f"release: {len(key_steps)} steps see the updater key (want 1, in sign)")
if key_steps:
    ks = key_steps[0][1]
    chk(ks.get("if") == "needs.build.outputs.updater == 'true'", "release: updater signing not gated on updater")
    chk(ss.index(ks) > ss.index(nt), "release: updater signing before the staple")
    chk('signer sign --app-version "$VERSION"' in ks["run"], "release: the updater artifact is not signed with --app-version")
    chk('tar -czf' in ks["run"], "release: the stapled .app is not tarred in the signing step")
    chk('grep -q "version:$VERSION"' in ks["run"], "release: .sig version not checked after signing")
    signer = next(s_ for s_ in ss if "npm ci --ignore-scripts" in s_.get("run", ""))
    chk(ss.index(signer) < ss.index(ks), "release: the signer is not installed before the signing step")
clean = next(s_ for s_ in ss if "delete-keychain" in s_.get("run", ""))
chk(clean.get("if") == "always()", "release: keychain removal not in always()")
chk("cortex-notary.p8" in clean["run"], "release: .p8 not removed in always()")
chk(ss.index(clean) == len(ss) - 1, "release: cleanup is not the last step of sign")
# publish
ps = pj["steps"]
ghs = next(s_ for s_ in ps if "gh release create" in s_.get("run", ""))
chk('grep -q "version:$VERSION"' in ghs["run"] and ghs["run"].index("version:$VERSION") < ghs["run"].index("gh release create"), "release: .sig version not checked before gh release create")
chk("--draft" in ghs["run"], "release: not a draft")
chk("--prerelease" in ghs["run"] and "PRERELEASE" in ghs["run"], "release: prerelease not wired")
lj = next(s_ for s_ in ps if "release-preflight.sh latest" in s_.get("run", ""))
chk(lj.get("if") == "needs.build.outputs.latestJson == 'true'", "release: latest.json not gated")
# ci.yml
o = on(ci)
chk("push" in o and "pull_request" in o, "ci: not on push and pull_request")
chk(ci.get("permissions") == {"contents": "read"}, "ci: permissions must be contents: read")
chk("secrets." not in raw[sys.argv[2]].replace("no secrets.", ""), "ci: uses a secret")
r = runs(ci)
for c in ("npm ci", "tsc --noEmit", "npm test", "cargo test"):
    chk(c in r, f"ci: missing {c}")
chk(any("actions/cache@" in s.get("uses", "") for s in steps(ci)), "ci: no cargo cache")
chk(any(s.get("with", {}).get("cache") == "npm" for s in steps(ci)), "ci: no npm cache")
# Integration of T26a/T27: the ratchet in `check`, a required `windows` job with cargo test and vitest.
port = ci["jobs"].get("portability", {})
prun = "\n".join(s.get("run", "") for s in port.get("steps", []))
chk("rustup target add x86_64-pc-windows-msvc" in prun and "tauri/scripts/portability.sh" in prun, "ci: no portability job")
pstep = next((s for s in port.get("steps", []) if "portability.sh" in s.get("run", "") and "test-" not in s.get("run", "")), {})
chk("github.event.pull_request.base.sha" in pstep.get("env", {}).get("CORTEX_PORTABILITY_BASE", "") and "github.event.before" in pstep.get("env", {}).get("CORTEX_PORTABILITY_BASE", ""), "ci: portability has no base ref")
pco = next((s for s in port.get("steps", []) if "actions/checkout@" in s.get("uses", "")), {})
chk(pco.get("with", {}).get("fetch-depth") == 0, "ci: portability checkout without history")
pcache = next((s for s in port.get("steps", []) if "actions/cache@" in s.get("uses", "")), {})
chk("cortex-portability" in pcache.get("with", {}).get("path", ""), "ci: portability work dir not cached")
chk(os.path.exists(os.path.join(os.path.dirname(sys.argv[1]), "..", "..", "rust-toolchain.toml")), "no rust-toolchain.toml at the repository root")
win = ci["jobs"].get("windows", {})
chk(win.get("runs-on") == "windows-latest", "ci: no windows-latest job")
wrun = "\n".join(s.get("run", "") for s in win.get("steps", []))
for c in ("npm ci", "npm test", "cargo test"):
    chk(c in wrun, f"ci: windows job missing {c}")
chk(not any("continue-on-error" in s for j in ci["jobs"].values() for s in [j, *j["steps"]]), "ci: continue-on-error")
for b in bad:
    print("  " + b)
sys.exit(1 if bad else 0)
PY
  [[ $fail == 0 ]] && echo "release: workflows parse ($PY) and pass the structure checks"
fi
if command -v actionlint > /dev/null; then
  actionlint ../.github/workflows/release.yml ../.github/workflows/ci.yml || no "actionlint"
else
  echo "release: actionlint not installed (not run)"
fi

# 6. The committed config stays inert.
/usr/bin/python3 -I -c 'import json,sys; c=json.load(open(sys.argv[1])); sys.exit(1 if "updater" in c.get("plugins",{}) or "createUpdaterArtifacts" in c.get("bundle",{}) else 0)' src-tauri/tauri.conf.json \
  || no "tauri.conf.json has updater config: the local build is no longer inert"

if (( fail == 0 )); then
  echo '{"smoke":"ok","versions":"ok","combinations":8,"latestJson":"signed+updater only","sentinelsLeaked":0,"workflows":"ok"}'
fi
exit $fail
