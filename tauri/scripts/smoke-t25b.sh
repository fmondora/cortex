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
# T30b (docs/impl/T30-windows-release-updates.md §2): every T25b output above is compared with its golden digest
# (taken from the T25b script before T30b); then macOS {none, all} × Windows {none, pfx, trusted, both} × updater
# key {absent, present}: the decision, both overlays, asset names, release notes and latest.json's platform keys
# (Windows only with Authenticode + key, macOS only signed + notarized + key; both Authenticode modes → exit ≠ 0);
# RELEASE_WINDOWS=false; the old `latest <out> <sig>` call; the new secrets' SENTINEL values nowhere.
# T34: RELEASE_WINDOWS unset builds Windows only with Authenticode (L14); `assets` accepts exactly the draft's
# files and refuses a planted, missing or non-regular one and a decision.json that disagrees with the build's
# outputs (H1); every upload is an exact file list, publish downloads each artifact into its own folder and checks
# the asset set before `gh release create`; `sign` and `sign-windows` read contents (M7).
# T35 (docs/impl/T35-updates-in-about.md): the version comes from the tag, so a tag that differs from the committed
# versions now passes (overlay-version.json carries it) and a tag outside vMAJOR.MINOR.PATCH fails; the golden
# digests ignore the one new decision key (`unsignedMacUpdates`, last) and the one new step output (last). Then
# RELEASE_UNSIGNED_MAC_UPDATES {unset, false, TRUE, true} × updater key {none, secret only, pubkey only, both} × Apple
# {none, signing only, all}: only `true` + both + no Developer ID changes anything (updater, overlay with
# plugins.cortex, latest.json macOS keys, no prerelease, «Not Apple-signed» notes, exact asset set); every other run
# has the digest of the same run without the variable; Windows never gets an unsigned updater; stamp-version.py on
# copies of the real files; scripts/tauri.mjs (dry run) adds CFBundleVersion; the workflow wiring of the opt-in.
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
  APPLE_API_KEY_P8 TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  AZURE_TENANT_ID AZURE_CLIENT_ID AZURE_SUBSCRIPTION_ID WINDOWS_PFX WINDOWS_PFX_PASSWORD
  TRUSTED_SIGNING_ENDPOINT TRUSTED_SIGNING_ACCOUNT TRUSTED_SIGNING_PROFILE)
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
    APPLE_API_KEY_P8 TAURI_SIGNING_PRIVATE_KEY AZURE_TENANT_ID AZURE_CLIENT_ID AZURE_SUBSCRIPTION_ID \
    TRUSTED_SIGNING_ENDPOINT TRUSTED_SIGNING_ACCOUNT TRUSTED_SIGNING_PROFILE WINDOWS_PFX WINDOWS_PFX_PASSWORD; do
    if (( ${@[(Ie)$s]} )); then has+=(HAS_$s=true); else has+=(HAS_$s=false); fi
  done
  local pub=""; (( ${@[(Ie)PUBKEY]} )) && pub=$PUB
  local rw=""; (( ${@[(Ie)NOWIN]} )) && rw=false; (( ${@[(Ie)WIN]} )) && rw=true
  # T35: OPTIN sets RELEASE_UNSIGNED_MAC_UPDATES=true; UMAC_VALUE sets any other value.
  local um=${UMAC_VALUE-}; (( ${@[(Ie)OPTIN]} )) && um=true
  # T35c: PREOK sets RELEASE_OPT_IN_PRERELEASE=true (review L3); PREOK_VALUE sets any other value.
  local po=${PREOK_VALUE-}; (( ${@[(Ie)PREOK]} )) && po=true
  env TAG=$tag REPOSITORY=${REPO_UNDER_TEST-fmondora/cortex} TAURI_CONF=${CONF_UNDER_TEST-$W/fx/tauri.conf.json} CARGO_TOML=$W/fx/Cargo.toml TAURI_UPDATER_PUBKEY=$pub \
    RELEASE_WINDOWS=$rw RELEASE_UNSIGNED_MAC_UPDATES=$um RELEASE_OPT_IN_PRERELEASE=$po GITHUB_OUTPUT=$d/github-output $has zsh $PRE check $d/out > $d/stdout 2> $d/stderr
  print -r -- $? > $d/code
}
code() { cat $W/runs/$1/code }
field() { /usr/bin/python3 -I -c 'import json,sys; v=json.load(open(sys.argv[1]))[sys.argv[2]]; print(str(v).lower() if isinstance(v,bool) else v)' $W/runs/$1/out/decision.json $2 }
overlay() { /usr/bin/python3 -I -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1])), sort_keys=True))' $W/runs/$1/out/overlay.json }

# 1. Versions. T35: the version comes from the tag; the committed versions are no longer compared with it.
fixture 0.1.1 0.1.1
run match v0.1.1
[[ $(code match) == 0 ]] || no "matching tag: exit $(code match) ($(cat $W/runs/match/stderr))"
vcheck() { # <run> <version>: decision, artifact and overlay-version.json carry the tag's version
  [[ $(code $1) == 0 ]] || { no "$1: exit $(code $1) ($(cat $W/runs/$1/stderr))"; return }
  [[ $(field $1 version) == $2 && $(field $1 artifact) == Cortex-$2-universal-UNSIGNED.zip ]] || no "$1: version $(field $1 version), artifact $(field $1 artifact)"
  [[ $(cat $W/runs/$1/out/overlay-version.json) == "{
  \"version\": \"$2\"
}" ]] || no "$1: overlay-version.json $(cat $W/runs/$1/out/overlay-version.json)"
  grep -qx "version=$2" $W/runs/$1/github-output || no "$1: step output version"
}
vcheck match 0.1.1
run tag-differs v0.1.2
vcheck tag-differs 0.1.2
fixture 0.1.1 0.1.0
run cargo-differs v0.2.0
vcheck cargo-differs 0.2.0
fixture 0.2.0 0.1.1
run conf-differs v0.1.1
vcheck conf-differs 0.1.1
fixture 0.1.1 0.1.1
run v-ten v10.20.30
vcheck v-ten 10.20.30
nbad=0
for t in 0.1.1 v0.1 v0.1.1.1 v0.1.1-beta v0.1.1+1 v01.1.1 v0.01.1 'v0.1.1 ' V0.1.1 vx.y.z v ''; do
  (( nbad++ ))
  run bad-tag-$nbad "$t"
  [[ $(code bad-tag-$nbad) != 0 ]] || no "the tag '$t' passed"
  grep -q 'the tag must be vMAJOR.MINOR.PATCH' $W/runs/bad-tag-$nbad/stderr || no "the tag '$t': not named ($(cat $W/runs/bad-tag-$nbad/stderr))"
  [[ -e $W/runs/bad-tag-$nbad/out/decision.json ]] && no "the tag '$t': a failed preflight wrote a decision"
done
REPO_UNDER_TEST="" run no-repo v0.1.1
[[ $(code no-repo) != 0 ]] || no "a run without REPOSITORY passed"
grep -q "REPOSITORY must be owner/name" $W/runs/no-repo/stderr || no "missing REPOSITORY not named"
echo "release: versions from the tag (v0.1.2 over 0.1.1, v0.2.0 over Cargo 0.1.0, v10.20.30); $nbad malformed tags refused; REPOSITORY required"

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

# 3b. T30b: every T25b output is byte-identical. Golden digests, taken from the T25b script before T30b, of:
# decision.json without the T30b keys (re-dumped as the script dumps it), overlay.json, notes.md, stdout and the
# first eight step outputs (the T25b ones, in order).
digest() { /usr/bin/python3 -I - $W/runs/$1 <<'PY'
import hashlib, json, os, sys
d = sys.argv[1]; o = os.path.join(d, "out")
dec = json.load(open(os.path.join(o, "decision.json"))); dec.pop("windows", None); dec.pop("releasePrerelease", None)
dec.pop("unsignedMacUpdates", None)  # T35: the one new key, last
parts = [json.dumps(dec, indent=2).encode(), open(os.path.join(o, "overlay.json"), "rb").read(),
         open(os.path.join(o, "notes.md"), "rb").read(), open(os.path.join(d, "stdout"), "rb").read(),
         b"".join(open(os.path.join(d, "github-output"), "rb").readlines()[:8])]
print(hashlib.sha256(b"\0".join(parts)).hexdigest()[:24])
PY
}
typeset -A GOLD
GOLD=(none 2c612bd5cb1a2b986dd3e216 sign-only f83391f90355f13a8641954e sign-notary 5e0c1af469a965932283cf60
  all 400424b5ab1e4ef6e302170a notary-no-sign 2c612bd5cb1a2b986dd3e216 updater-only 2c612bd5cb1a2b986dd3e216
  key-no-pubkey 5e0c1af469a965932283cf60 partial-sign 2c612bd5cb1a2b986dd3e216 fork e17eb0a8335a0572d3263144)
for n in ${(ko)GOLD}; do
  [[ $(digest $n) == $GOLD[$n] ]] || no "$n: a T25b output changed (decision, overlay, notes, stdout or step outputs)"
done
echo "release: T25b outputs byte-identical to their golden digests (${#GOLD} runs)"

# 3c. T30b: Windows. macOS {none, all} × Windows {none, pfx, trusted, both} × updater key {absent, present}.
TRUSTED=(AZURE_TENANT_ID AZURE_CLIENT_ID AZURE_SUBSCRIPTION_ID TRUSTED_SIGNING_ENDPOINT TRUSTED_SIGNING_ACCOUNT TRUSTED_SIGNING_PROFILE)
PFX=(WINDOWS_PFX WINDOWS_PFX_PASSWORD)
KEY=(TAURI_SIGNING_PRIVATE_KEY PUBKEY)
print -r -- "SIGNATURE-OF-THE-WINDOWS-INSTALLER" > $W/fake-win.sig
typeset -A MACGOLD
MACGOLD=(00 none 01 updater-only 10 sign-notary 11 all)
# check <run> <mac 0|1> <windows mode> <key 0|1> <macOS golden run>
wcheck() { /usr/bin/python3 -I - $W/runs/$1 $2 $3 $4 $PUB <<'PY'
import json, os, sys
d, m, w, k, pub = sys.argv[1:]
m, k = m == "1", k == "1"
o = os.path.join(d, "out")
dec = json.load(open(os.path.join(o, "decision.json")))
win = dec.get("windows") or {}
bad = []
def chk(c, msg):
    if not c: bad.append(msg)
signed = w in ("pfx", "trusted")
upd = signed and k
want = {"build": True, "authenticode": w, "updater": upd, "unsigned": not signed,
        "artifact": "Cortex-0.1.1-x64-setup.exe" if signed else "Cortex-0.1.1-x64-setup-UNSIGNED.exe",
        "updaterArtifact": "Cortex-0.1.1-x64-setup.exe" if upd else None}
for key, v in want.items():
    chk(win.get(key) == v, f"windows.{key} = {win.get(key)!r}, want {v!r}")
chk(list(dec)[-3:] == ["windows", "releasePrerelease", "unsignedMacUpdates"], f"the T30b/T35 keys are not after the macOS ones: {list(dec)}")
chk(dec.get("releasePrerelease") == ((not m) or (not signed)), f"releasePrerelease = {dec.get('releasePrerelease')}")
ov = json.load(open(os.path.join(o, "overlay-windows.json")))
b = ov.get("bundle", {})
chk(b.get("targets") == ["nsis"] and b.get("windows") == {"nsis": {"installMode": "currentUser"}}, f"overlay-windows: not NSIS per user: {b}")
chk("icons/icon.ico" in b.get("icon", []), "overlay-windows: no icons/icon.ico")
endpoint = "https://github.com/fmondora/cortex/releases/latest/download/latest.json"
if upd:
    chk(ov.get("plugins") == {"updater": {"pubkey": pub, "endpoints": [endpoint], "windows": {"installMode": "passive"}}}, f"overlay-windows: updater {ov.get('plugins')}")
    chk(b.get("createUpdaterArtifacts") is False, "overlay-windows: createUpdaterArtifacts not false")
else:
    chk("plugins" not in ov and "createUpdaterArtifacts" not in b, "overlay-windows: an updater for a build that gets none")
notes = open(os.path.join(o, "notes.md")).read()
rn = open(os.path.join(o, "release-notes.md")).read()
chk(rn.startswith(notes), "release-notes.md does not start with notes.md")
chk(("Windows installer unsigned: not for distribution." in rn) == (not signed), "release-notes: the Windows unsigned line")
chk("Cortex 0.1.1 for Windows (x64, installed per user)." in rn, "release-notes: no Windows paragraph")
gh = open(os.path.join(d, "github-output")).read().splitlines()
for line in (f"windowsBuild=true", f"windowsAuthenticode={w}", f"windowsUpdater={str(upd).lower()}",
             f"windowsUnsigned={str(not signed).lower()}", f"windowsArtifact={want['artifact']}",
             f"windowsUpdaterArtifact={want['updaterArtifact'] or ''}",
             f"releasePrerelease={str((not m) or (not signed)).lower()}"):
    chk(line in gh, f"step output missing: {line}")
chk(any(l == "windowsOverlay=" + json.dumps(ov, separators=(",", ":")) for l in gh), "step output windowsOverlay is not overlay-windows.json")
for b_ in bad:
    print(b_)
sys.exit(1 if bad else 0)
PY
}
# latest-keys <run> : the platform keys of its latest.json, sorted, space-separated.
latest_keys() { /usr/bin/python3 -I - $W/runs/$1/out/latest.json <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
mac = "https://github.com/fmondora/cortex/releases/download/v0.1.1/Cortex-0.1.1-universal.app.tar.gz"
win = "https://github.com/fmondora/cortex/releases/download/v0.1.1/Cortex-0.1.1-x64-setup.exe"
for k, v in d["platforms"].items():
    want = (mac, "SIGNATURE-OF-THE-SMOKE") if k.startswith("darwin") else (win, "SIGNATURE-OF-THE-WINDOWS-INSTALLER")
    if (v["url"], v["signature"]) != want:
        print(f"bad-entry:{k}")
if any(k.startswith("windows") for k in d["platforms"]) and "for Windows" not in d["notes"]:
    print("no-windows-notes")
print(" ".join(sorted(d["platforms"])))
PY
}
MACKEYS="darwin-aarch64 darwin-aarch64-app darwin-x86_64 darwin-x86_64-app"
WINKEYS="windows-x86_64 windows-x86_64-nsis"
wruns=0
for m in 0 1; do for w in none pfx trusted both; do for k in 0 1; do
  n=win-m$m-$w-k$k; a=()
  (( m )) && a+=($SIGN $NOTARY)
  [[ $w == pfx || $w == both ]] && a+=($PFX)
  [[ $w == trusted || $w == both ]] && a+=($TRUSTED)
  (( k )) && a+=($KEY)
  # T34 (L14): an unsigned Windows build only when asked for (RELEASE_WINDOWS=true).
  [[ $w == none ]] && a+=(WIN)
  run $n v0.1.1 $a; (( wruns++ ))
  if [[ $w == both ]]; then
    [[ $(code $n) != 0 ]] || no "$n: two Authenticode modes passed"
    grep -q "two Authenticode modes configured" $W/runs/$n/stderr || no "$n: the two modes not named: $(cat $W/runs/$n/stderr)"
    [[ -e $W/runs/$n/out/decision.json ]] && no "$n: a failed preflight wrote a decision"
    continue
  fi
  [[ $(code $n) == 0 ]] || { no "$n: exit $(code $n) ($(cat $W/runs/$n/stderr))"; continue }
  wcheck $n $m $w $k > $W/runs/$n/check 2>&1 || no "$n: $(tr '\n' ';' < $W/runs/$n/check)"
  # The macOS outputs do not depend on Windows: the same digest as the T25b run with the same Apple secrets and key.
  [[ $(digest $n) == $GOLD[$MACGOLD[$m$k]] ]] || no "$n: the macOS outputs differ from $MACGOLD[$m$k]'s"
  mac=0; (( m && k )) && mac=1
  win=0; [[ $w != none ]] && (( k )) && win=1
  o=$W/runs/$n/out
  # A signature for a platform that is not eligible is refused, and writes nothing.
  if (( ! mac )); then
    zsh $PRE latest $o --darwin $W/fake.sig --windows $W/fake-win.sig > $W/runs/$n/latest-bad 2>&1 && no "$n: latest took a macOS signature"
  fi
  if (( ! win )); then
    zsh $PRE latest $o --darwin $W/fake.sig --windows $W/fake-win.sig > $W/runs/$n/latest-bad 2>&1 && no "$n: latest took a Windows signature"
  fi
  [[ -e $o/latest.json ]] && no "$n: a refused latest wrote latest.json"
  args=(); (( mac )) && args+=(--darwin $W/fake.sig); (( win )) && args+=(--windows $W/fake-win.sig)
  if (( mac || win )); then
    zsh $PRE latest $o $args > $W/runs/$n/latest-out 2>&1 || { no "$n: latest failed: $(cat $W/runs/$n/latest-out)"; continue }
    want=""; (( mac )) && want=$MACKEYS; (( win )) && want="${want:+$want }$WINKEYS"
    got=$(latest_keys $n)
    [[ $got == $want ]] || no "$n: latest.json platforms «$got», want «$want»"
  else
    zsh $PRE latest $o --darwin $W/fake.sig > $W/runs/$n/latest-out 2>&1 && no "$n: latest.json for a build with no eligible platform"
    [[ -e $o/latest.json ]] && no "$n: has a latest.json"
  fi
done; done; done
# RELEASE_WINDOWS=false: no Windows at all, macOS exactly as T25b (even with a .pfx configured).
run nowin v0.1.1 $SIGN $NOTARY $PFX $KEY NOWIN
if [[ $(code nowin) == 0 ]]; then
  /usr/bin/python3 -I - $W/runs/nowin <<'PY' > $W/runs/nowin/check 2>&1 || no "nowin: $(tr '\n' ';' < $W/runs/nowin/check)"
import json, os, sys
d = sys.argv[1]; o = os.path.join(d, "out")
dec = json.load(open(os.path.join(o, "decision.json")))
assert dec["windows"] == {"build": False, "authenticode": "none", "updater": False, "unsigned": False,
                          "artifact": None, "updaterArtifact": None, "notes": None}, dec["windows"]
assert dec["releasePrerelease"] is False, dec
assert json.load(open(os.path.join(o, "overlay-windows.json"))) == {}
assert open(os.path.join(o, "release-notes.md")).read() == open(os.path.join(o, "notes.md")).read()
assert "windowsBuild=false" in open(os.path.join(d, "github-output")).read().splitlines()
PY
  [[ $(digest nowin) == $GOLD[all] ]] || no "nowin: the macOS outputs differ from T25b's"
  zsh $PRE latest $W/runs/nowin/out --windows $W/fake-win.sig > /dev/null 2>&1 && no "nowin: latest took a Windows signature"
  zsh $PRE latest $W/runs/nowin/out $W/fake.sig > /dev/null 2>&1 || no "nowin: the T25b form of latest failed"
  [[ $(latest_keys nowin) == $MACKEYS ]] || no "nowin: latest.json platforms $(latest_keys nowin)"
else
  no "nowin: exit $(code nowin)"
fi
# The release notes again, as `publish` makes them (`notes`), equal the ones `check` wrote.
cp $W/runs/win-m1-none-k1/out/release-notes.md $W/release-notes.check
rm $W/runs/win-m1-none-k1/out/release-notes.md
zsh $PRE notes $W/runs/win-m1-none-k1/out > /dev/null 2>&1 || no "notes failed"
cmp -s $W/release-notes.check $W/runs/win-m1-none-k1/out/release-notes.md || no "notes: release-notes.md differs from check's"
# With the committed tauri.conf.json: the Windows overlay keeps its icons and adds icons/icon.ico, which exists.
real=$(/usr/bin/python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["version"])' src-tauri/tauri.conf.json)
fixture $real $real
CONF_UNDER_TEST=src-tauri/tauri.conf.json run realconf v$real WIN
/usr/bin/python3 -I - $W/runs/realconf/out/overlay-windows.json src-tauri <<'PY' || no "realconf: overlay-windows icons"
import json, os, sys
icons = json.load(open(sys.argv[1]))["bundle"]["icon"]
conf = json.load(open(os.path.join(sys.argv[2], "tauri.conf.json")))["bundle"]["icon"]
assert icons == conf + ["icons/icon.ico"], icons
assert all(os.path.isfile(os.path.join(sys.argv[2], i)) for i in icons), icons
PY
fixture 0.1.1 0.1.1
echo "release: Windows: $wruns combinations (macOS none/all × Authenticode none/pfx/trusted/both × updater key) as expected; RELEASE_WINDOWS=false keeps macOS as T25b"

# 3d. T34 (L14): RELEASE_WINDOWS unset → Windows only with Authenticode; never a prerelease because of Windows.
run l14-unset v0.1.1 $SIGN $NOTARY $KEY
if [[ $(code l14-unset) == 0 ]]; then
  [[ $(/usr/bin/python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print(d["windows"]["build"], d["releasePrerelease"])' $W/runs/l14-unset/out/decision.json) == "False False" ]] \
    || no "l14-unset: Windows built (or a prerelease) without Authenticode and without RELEASE_WINDOWS=true"
  grep -qx "windowsBuild=false" $W/runs/l14-unset/github-output || no "l14-unset: step output windowsBuild not false"
  [[ $(digest l14-unset) == $GOLD[all] ]] || no "l14-unset: the macOS outputs differ from T25b's"
else
  no "l14-unset: exit $(code l14-unset)"
fi
for m in pfx trusted; do
  a=($SIGN $NOTARY $KEY); [[ $m == pfx ]] && a+=($PFX) || a+=($TRUSTED)
  run l14-unset-$m v0.1.1 $a
  [[ $(/usr/bin/python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); w=d["windows"]; print(w["build"], w["authenticode"], d["releasePrerelease"])' $W/runs/l14-unset-$m/out/decision.json 2>/dev/null) == "True $m False" ]] \
    || no "l14-unset-$m: Authenticode configured but Windows not built signed"
done
run l14-true v0.1.1 $SIGN $NOTARY $KEY WIN
[[ $(/usr/bin/python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); w=d["windows"]; print(w["build"], w["unsigned"], d["releasePrerelease"])' $W/runs/l14-true/out/decision.json 2>/dev/null) == "True True True" ]] \
  || no "l14-true: RELEASE_WINDOWS=true does not build the unsigned installer"
echo "release: RELEASE_WINDOWS unset builds Windows only with Authenticode (no prerelease from Windows); true builds it unsigned"

# 3e. T34 (H1): `assets` accepts exactly the draft's files (names and count) and a decision.json that matches the
# build's outputs.
# assets_env <run> : the build job's outputs of that run, as the publish step passes them.
assets_env() { /usr/bin/python3 -I - $W/runs/$1/out/decision.json <<'PY'
import json, sys
d = json.load(open(sys.argv[1])); w = d.get("windows") or {}
b = lambda v: str(bool(v)).lower()
for k, v in (("VERSION", d["version"]), ("ARTIFACT", d["artifact"]), ("UPDATER", b(d["updater"])),
             ("LATEST_JSON", b(d["latestJson"])), ("WINDOWS_BUILD", b(w.get("build"))),
             ("WINDOWS_ARTIFACT", w.get("artifact") or ""), ("WINDOWS_UPDATER", b(w.get("updater")))):
    print(f"{k}={v}")
PY
}
# want_assets <run> : the expected names, one per line (independent of the script: from the decision's rules).
want_assets() { /usr/bin/python3 -I - $W/runs/$1/out/decision.json <<'PY'
import json, sys
d = json.load(open(sys.argv[1])); w = d.get("windows") or {}
v = d["version"]
names = [d["artifact"]]
if d["updater"]:
    names += [f"Cortex-{v}-universal.app.tar.gz", f"Cortex-{v}-universal.app.tar.gz.sig"]
if w.get("build"):
    names.append(w["artifact"])
if w.get("updater"):
    names.append(w["artifact"] + ".sig")
if d["latestJson"] or w.get("updater"):
    names.append("latest.json")
print("\n".join(names))
PY
}
aruns=0
for n in none all win-m1-none-k1 win-m1-pfx-k1 win-m0-trusted-k1 win-m0-pfx-k0 win-m1-trusted-k0 nowin l14-unset l14-unset-pfx; do
  [[ -r $W/runs/$n/out/decision.json ]] || { no "assets: no decision for $n"; continue }
  A=$W/assets/$n; rm -rf $A; mkdir -p $A
  want_assets $n | while IFS= read -r f; do print -r -- x > $A/$f; done
  E=($(assets_env $n))
  env $E zsh $PRE assets $W/runs/$n/out $A > $W/assets/$n.ok 2>&1 || no "assets $n: the exact set refused: $(cat $W/assets/$n.ok)"
  (( aruns++ ))
  # A file planted by a secret-less job (another name, a hidden one, a folder) is refused.
  for planted in planted.zip .hidden latest.json.bak; do
    print -r -- x > $A/$planted
    env $E zsh $PRE assets $W/runs/$n/out $A > /dev/null 2>&1 && no "assets $n: accepted a planted $planted"
    rm -f $A/$planted
  done
  mkdir $A/dir; env $E zsh $PRE assets $W/runs/$n/out $A > /dev/null 2>&1 && no "assets $n: accepted a folder"; rmdir $A/dir
  # A missing one is refused, and so is an expected name that is a symlink.
  first=$(want_assets $n | head -1)
  mv $A/$first $W/assets/moved
  env $E zsh $PRE assets $W/runs/$n/out $A > /dev/null 2>&1 && no "assets $n: accepted a missing $first"
  ln -s $W/assets/moved $A/$first
  env $E zsh $PRE assets $W/runs/$n/out $A > /dev/null 2>&1 && no "assets $n: accepted a symlink for $first"
  rm $A/$first; mv $W/assets/moved $A/$first
  # decision.json must agree with the build's outputs.
  env $E ARTIFACT=Cortex-9.9.9-universal.zip zsh $PRE assets $W/runs/$n/out $A > /dev/null 2>&1 && no "assets $n: a decision.json that disagrees with the build passed"
  env ${E:#WINDOWS_UPDATER=*} zsh $PRE assets $W/runs/$n/out $A > /dev/null 2>&1 && no "assets $n: passed without the build's outputs"
done
echo "release: assets: exactly the draft's files in $aruns decisions; planted, missing, symlinked, mismatched refused"

# 3f. T35: RELEASE_UNSIGNED_MAC_UPDATES. Only `true`, with the updater key (secret + pubkey) and no Developer ID
# signing, changes anything; every other run has the digest of the same run without the variable.
t35runs=0
# t35 <name> <value|-> <secrets…>: one run with the variable set to <value> ('-': unset).
t35() { local n=$1 v=$2; shift 2; if [[ $v == - ]]; then UMAC_VALUE="" run $n v0.1.1 $@; else UMAC_VALUE=$v run $n v0.1.1 $@; fi; (( t35runs++ )) }
for apple in none sign all; do for key in none secret pubkey both; do
  a=()
  [[ $apple == sign ]] && a+=($SIGN)
  [[ $apple == all ]] && a+=($SIGN $NOTARY)
  [[ $key == secret || $key == both ]] && a+=(TAURI_SIGNING_PRIVATE_KEY)
  [[ $key == pubkey || $key == both ]] && a+=(PUBKEY)
  t35 t35-$apple-$key-unset - $a
  [[ $(code t35-$apple-$key-unset) == 0 ]] || { no "t35-$apple-$key-unset: exit $(code t35-$apple-$key-unset)"; continue }
  ref=$(digest t35-$apple-$key-unset)
  [[ $(field t35-$apple-$key-unset unsignedMacUpdates) == false ]] || no "t35-$apple-$key-unset: unsignedMacUpdates without the variable"
  grep -qx "unsignedMacUpdates=false" $W/runs/t35-$apple-$key-unset/github-output || no "t35-$apple-$key-unset: step output unsignedMacUpdates"
  for v in false TRUE yes 1 true; do
    n=t35-$apple-$key-$v
    t35 $n $v $a
    [[ $(code $n) == 0 ]] || { no "$n: exit $(code $n)"; continue }
    if [[ $v == true && $apple == none && $key == both ]]; then
      [[ $(digest $n) != $ref ]] || no "$n: the opt-in changed nothing"
      continue
    fi
    [[ $(digest $n) == $ref ]] || no "$n: differs from the same run without the variable"
    [[ $(field $n unsignedMacUpdates) == false ]] || no "$n: unsignedMacUpdates"
    cmp -s $W/runs/$n/out/overlay.json $W/runs/t35-$apple-$key-unset/out/overlay.json || no "$n: overlay differs"
  done
done; done
# The opt-in run: the updater, the overlay with plugins.cortex, the macOS keys of latest.json, no prerelease.
n=t35-none-both-true
/usr/bin/python3 -I - $W/runs/$n $PUB <<'PY' > $W/runs/$n/check 2>&1 || no "$n: $(tr '\n' ';' < $W/runs/$n/check)"
import json, os, sys
d, pub = sys.argv[1:]
o = os.path.join(d, "out")
dec = json.load(open(os.path.join(o, "decision.json")))
want = {"sign": False, "notarize": False, "updater": True, "unsigned": True, "prerelease": False, "latestJson": True,
        "artifact": "Cortex-0.1.1-universal-UNSIGNED.zip", "updaterArtifact": "Cortex-0.1.1-universal.app.tar.gz",
        "releasePrerelease": False, "unsignedMacUpdates": True}
for k, v in want.items():
    assert dec[k] == v, (k, dec[k], v)
assert dec["windows"]["build"] is False and dec["windows"]["updater"] is False, dec["windows"]
ov = json.load(open(os.path.join(o, "overlay.json")))
assert ov == {"bundle": {"createUpdaterArtifacts": False},
              "plugins": {"updater": {"pubkey": pub, "endpoints": ["https://github.com/fmondora/cortex/releases/latest/download/latest.json"]},
                          "cortex": {"unsignedMacUpdates": True}}}, ov
notes = open(os.path.join(o, "notes.md")).read()
assert notes.startswith("Not Apple-signed (ad-hoc build), not for distribution:"), notes
assert "Unsigned build" not in notes, notes
assert "Cortex 0.1.1 for macOS" in notes, notes
assert open(os.path.join(o, "release-notes.md")).read() == notes
gh = open(os.path.join(d, "github-output")).read().splitlines()
for line in ("updater=true", "latestJson=true", "prerelease=false", "releasePrerelease=false", "unsignedMacUpdates=true", "sign=false"):
    assert line in gh, line
assert gh[-1] == "unsignedMacUpdates=true", gh[-1]
PY
o=$W/runs/$n/out
zsh $PRE latest $o --darwin $W/fake.sig > $W/runs/$n/latest-out 2>&1 || no "$n: latest failed: $(cat $W/runs/$n/latest-out)"
[[ $(latest_keys $n) == $MACKEYS ]] || no "$n: latest.json platforms $(latest_keys $n)"
grep -q 'Not Apple-signed' $o/latest.json || no "$n: latest.json notes do not say «Not Apple-signed»"
zsh $PRE latest $o --windows $W/fake-win.sig > /dev/null 2>&1 && no "$n: latest took a Windows signature"
# The exact asset set: the UNSIGNED zip, the .app.tar.gz, its .sig and latest.json.
A=$W/assets/$n; rm -rf $A; mkdir -p $A
[[ $(want_assets $n | tr '\n' ' ') == "Cortex-0.1.1-universal-UNSIGNED.zip Cortex-0.1.1-universal.app.tar.gz Cortex-0.1.1-universal.app.tar.gz.sig latest.json " ]] \
  || no "$n: expected assets $(want_assets $n | tr '\n' ' ')"
want_assets $n | while IFS= read -r f; do print -r -- x > $A/$f; done
E=($(assets_env $n))
env $E zsh $PRE assets $o $A > /dev/null 2>&1 || no "$n: assets refused the exact set"
rm $A/latest.json
env $E zsh $PRE assets $o $A > /dev/null 2>&1 && no "$n: assets accepted the set without latest.json"
print -r -- x > $A/latest.json; print -r -- x > $A/Cortex-0.1.1-x64-setup.exe
env $E zsh $PRE assets $o $A > /dev/null 2>&1 && no "$n: assets accepted a Windows installer"
# Windows never gets an unsigned updater: the opt-in with RELEASE_WINDOWS=true builds the UNSIGNED installer, no .sig,
# no Windows keys, and the draft becomes a prerelease again (with a warning); with a .pfx the Windows updater is T30's.
# T35c (review L3): without RELEASE_OPT_IN_PRERELEASE=true that combination fails, writing nothing; `TRUE` is not true.
for v in - TRUE; do
  n=t35-win-unsigned-refused-$v
  if [[ $v == - ]]; then t35 $n true TAURI_SIGNING_PRIVATE_KEY PUBKEY WIN; else
    UMAC_VALUE=true PREOK_VALUE=$v run $n v0.1.1 TAURI_SIGNING_PRIVATE_KEY PUBKEY WIN; (( t35runs++ )); fi
  [[ $(code $n) != 0 ]] || no "$n: the opt-in with an unsigned Windows installer passed"
  grep -q "RELEASE_OPT_IN_PRERELEASE=true" $W/runs/$n/stderr || no "$n: the refusal does not name the override"
  [[ -e $W/runs/$n/out/decision.json ]] && no "$n: wrote a decision"
done
t35 t35-win-unsigned true TAURI_SIGNING_PRIVATE_KEY PUBKEY WIN PREOK
n=t35-win-unsigned
if [[ $(code $n) == 0 ]]; then
  [[ $(/usr/bin/python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); w=d["windows"]; print(d["unsignedMacUpdates"], w["build"], w["unsigned"], w["updater"], w["updaterArtifact"], d["prerelease"], d["releasePrerelease"])' $W/runs/$n/out/decision.json) == "True True True False None False True" ]] \
    || no "$n: Windows got an updater, or the prerelease rule is wrong"
  grep -q "installed apps will not see the macOS update" $W/runs/$n/stderr || no "$n: no warning about the prerelease"
  [[ $(/usr/bin/python3 -I -c 'import json,sys; o=json.load(open(sys.argv[1])); print("plugins" in o, o.get("version"))' $W/runs/$n/out/overlay-windows.json) == "False 0.1.1" ]] \
    || no "$n: the Windows overlay has an updater or no version"
  zsh $PRE latest $W/runs/$n/out --darwin $W/fake.sig --windows $W/fake-win.sig > /dev/null 2>&1 && no "$n: latest took a Windows signature"
  zsh $PRE latest $W/runs/$n/out --darwin $W/fake.sig > /dev/null 2>&1 || no "$n: latest for macOS failed"
  [[ $(latest_keys $n) == $MACKEYS ]] || no "$n: latest.json platforms $(latest_keys $n)"
else
  no "$n: exit $(code $n)"
fi
t35 t35-win-pfx true TAURI_SIGNING_PRIVATE_KEY PUBKEY $PFX
[[ $(/usr/bin/python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); w=d["windows"]; print(d["unsignedMacUpdates"], w["authenticode"], w["updater"], d["releasePrerelease"])' $W/runs/t35-win-pfx/out/decision.json 2>/dev/null) == "True pfx True False" ]] \
  || no "t35-win-pfx: the Windows decision is not T30's"
t35 t35-win-none true TAURI_SIGNING_PRIVATE_KEY PUBKEY
[[ $(field t35-win-none releasePrerelease) == false ]] || no "t35-win-none: a prerelease"
[[ -s $W/runs/t35-win-none/stderr ]] && no "t35-win-none: warns without reason: $(cat $W/runs/t35-win-none/stderr)"
# The Windows overlay carries the tag's version (T35).
[[ $(/usr/bin/python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("version"))' $W/runs/win-m1-pfx-k1/out/overlay-windows.json) == 0.1.1 ]] || no "overlay-windows.json without the version"
echo "release: T35 opt-in: $t35runs runs; only true + updater key + no Developer ID changes the build (updater, latest.json macOS keys, no prerelease, «Not Apple-signed»); Windows never unsigned-updated"

# 3g. T35: stamp-version.py on copies of the real files; scripts/tauri.mjs (dry run) adds CFBundleVersion.
S=$W/stamp; rm -rf $S; mkdir -p $S/src-tauri
cp package.json package-lock.json $S/ && cp src-tauri/Cargo.toml src-tauri/Cargo.lock $S/src-tauri/
/usr/bin/python3 -I scripts/stamp-version.py 0.2.0 $S > $W/stamp.out 2>&1 || no "stamp-version failed: $(cat $W/stamp.out)"
/usr/bin/python3 -I - . $S 0.2.0 <<'PY' > $W/stamp.check 2>&1 || no "stamp-version: $(tr '\n' ';' < $W/stamp.check)"
import difflib, json, re, sys
src, dst, v = sys.argv[1:]
want = {"package.json": 1, "package-lock.json": 2, "src-tauri/Cargo.toml": 1, "src-tauri/Cargo.lock": 1}
for f, n in want.items():
    a = open(f"{src}/{f}").read().splitlines(); b = open(f"{dst}/{f}").read().splitlines()
    changed = [l for l in difflib.unified_diff(a, b, lineterm="", n=0) if l.startswith("+") and not l.startswith("+++")]
    assert len(changed) == n and all(v in l for l in changed), (f, changed)
assert json.load(open(f"{dst}/package.json"))["version"] == v
lock = json.load(open(f"{dst}/package-lock.json"))
assert lock["version"] == v and lock["packages"][""]["version"] == v
assert re.search(r'(?m)^\[package\]\nname = "cortex-tauri"\nversion = "%s"' % re.escape(v), open(f"{dst}/src-tauri/Cargo.toml").read())
assert re.search(r'(?m)^name = "cortex-tauri"\nversion = "%s"' % re.escape(v), open(f"{dst}/src-tauri/Cargo.lock").read())
PY
# T35c (review H1): the same files with CRLF line endings (a Windows checkout with core.autocrlf=true): stamped,
# and written back CRLF with only the version lines changed.
C=$W/stamp-crlf; rm -rf $C; mkdir -p $C/src-tauri
/usr/bin/python3 -I - . $C <<'PY' || no "stamp-version CRLF fixtures"
import sys
src, dst = sys.argv[1:]
for f in ("package.json", "package-lock.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock"):
    open(f"{dst}/{f}", "wb").write(open(f"{src}/{f}", "rb").read().replace(b"\r\n", b"\n").replace(b"\n", b"\r\n"))
PY
/usr/bin/python3 -I scripts/stamp-version.py 0.2.0 $C > $W/stamp-crlf.out 2>&1 || no "stamp-version on CRLF failed: $(cat $W/stamp-crlf.out)"
/usr/bin/python3 -I - $S $C <<'PY' > $W/stamp-crlf.check 2>&1 || no "stamp-version CRLF: $(tr '\n' ';' < $W/stamp-crlf.check)"
import sys
lf, crlf = sys.argv[1:]
for f in ("package.json", "package-lock.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock"):
    b = open(f"{crlf}/{f}", "rb").read()
    assert b.count(b"\n") == b.count(b"\r\n"), (f, "a bare LF was written")
    assert b.replace(b"\r\n", b"\n") == open(f"{lf}/{f}", "rb").read(), (f, "CRLF result differs from the LF one")
PY
for bad in 0.2 v0.2.0 0.2.0-beta 01.2.0; do
  cp -p $S/package.json $W/stamp.before
  /usr/bin/python3 -I scripts/stamp-version.py $bad $S > /dev/null 2>&1 && no "stamp-version took '$bad'"
  cmp -s $S/package.json $W/stamp.before || no "stamp-version '$bad' wrote a file"
done
HEADC=$(git rev-parse --short=7 HEAD)
dry() { env CORTEX_TAURI_DRY_RUN=1 CORTEX_COMMIT= node scripts/tauri.mjs "$@" }
[[ $(dry build --ci --config x.json 2>/dev/null) == "[\"build\",\"--config\",\"{\\\"bundle\\\":{\\\"macOS\\\":{\\\"bundleVersion\\\":\\\"$HEADC\\\"}}}\",\"--ci\",\"--config\",\"x.json\"]" ]] \
  || no "tauri.mjs build: $(dry build --ci --config x.json)"
[[ $(env CORTEX_TAURI_DRY_RUN=1 CORTEX_COMMIT=0123456789abcdef node scripts/tauri.mjs bundle) == '["bundle","--config","{\"bundle\":{\"macOS\":{\"bundleVersion\":\"0123456\"}}}"]' ]] \
  || no "tauri.mjs bundle with CORTEX_COMMIT"
[[ $(env CORTEX_TAURI_DRY_RUN=1 CORTEX_COMMIT='x; rm' node scripts/tauri.mjs build) == "[\"build\",\"--config\",\"{\\\"bundle\\\":{\\\"macOS\\\":{\\\"bundleVersion\\\":\\\"$HEADC\\\"}}}\"]" ]] \
  || no "tauri.mjs: a non-hex CORTEX_COMMIT was used"
for c in dev 'signer sign' info; do
  [[ $(env CORTEX_TAURI_DRY_RUN=1 node scripts/tauri.mjs ${=c}) != *bundleVersion* ]] || no "tauri.mjs adds a config to '$c'"
done
[[ $(/usr/bin/python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["scripts"]["tauri"])' package.json) == "node scripts/tauri.mjs" ]] || no "npm run tauri does not go through scripts/tauri.mjs"
echo "release: stamp-version.py changes only the five version lines; tauri.mjs adds CFBundleVersion $HEADC to build/bundle only"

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
# T30a: plus four Windows jobs with the same split.
jobs = rel["jobs"]
WIN = ["build-windows", "sign-windows-exe", "bundle-windows", "sign-windows"]
chk(sorted(jobs) == sorted(["build", "sign", "publish"] + WIN), f"release: jobs must be build, sign, publish + {WIN}: {sorted(jobs)}")
bj, sj, pj = (jobs.get(k, {"steps": []}) for k in ("build", "sign", "publish"))
for k in ("build", "sign", "publish"):
    chk(jobs.get(k, {}).get("runs-on") == "macos-latest", f"release: {k} not macos-latest")
chk(bj.get("permissions") == {"contents": "read"}, "release: build permissions must be contents: read")
chk(sj.get("permissions") == {"contents": "read"}, "release: sign must read contents only (T34 M7: it checks out the lockfile)")
chk(pj.get("permissions") == {"contents": "write"}, "release: publish permissions must be contents: write only")
# T35: sign also runs for the ad-hoc build with the opt-in (updater signing only).
chk(sj.get("needs") == "build" and sj.get("if") == "needs.build.outputs.sign == 'true' || needs.build.outputs.unsignedMacUpdates == 'true'", "release: sign does not follow build or is not gated on sign / the opt-in")
# T30b: publish needs every job; the optional ones may be skipped, never failed.
chk(sorted(pj.get("needs", [])) == sorted(["build", "sign"] + WIN), "release: publish does not follow every job")
for k in ["sign"] + WIN:
    chk(f"(needs.{k}.result == 'success' || needs.{k}.result == 'skipped')" in pj.get("if", ""), f"release: publish does not accept a skipped {k}")
chk(pj.get("if", "").startswith("always() && needs.build.result == 'success'"), "release: publish runs after a failed build")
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
pre_env_ = pre.get("env", {})
# T35c (review N1): how every updater .sig's version is checked (anchored: 1.2.3 must not match version:1.2.34).
SIG_GREP = 'grep -qE "(^|[[:space:]])version:${VERSION//./\\\\.}([[:space:]]|$)"'
# T30a: the Trusted Signing endpoint, account and profile are variables: their presence, not their value.
VAR_PRESENCE = {"TRUSTED_SIGNING_ENDPOINT", "TRUSTED_SIGNING_ACCOUNT", "TRUSTED_SIGNING_PROFILE"}
for k, v in pre["env"].items():
    if k.startswith("HAS_"):
        ctx = "vars" if k[4:] in VAR_PRESENCE else "secrets"
        chk(v == "${{ %s.%s != '' }}" % (ctx, k[4:]), f"release: {k} is not a presence boolean")
for k in ("AZURE_TENANT_ID", "AZURE_CLIENT_ID", "AZURE_SUBSCRIPTION_ID", "WINDOWS_PFX", "WINDOWS_PFX_PASSWORD", *sorted(VAR_PRESENCE)):
    chk(f"HAS_{k}" in pre["env"], f"release: the preflight misses HAS_{k}")
chk(pre["env"].get("RELEASE_WINDOWS") == "${{ vars.RELEASE_WINDOWS }}", "release: RELEASE_WINDOWS not passed to the preflight")
# T30a: the macOS jobs' steps are those of T25b (only the preflight's Windows presence booleans are new).
def fingerprint(job):
    import hashlib
    sts = json.loads(json.dumps(jobs.get(job, {}).get("steps", [])))
    for s_ in sts:
        if s_.get("id") == "pre":
            s_["env"] = {k: v for k, v in s_["env"].items() if k in ("TAG", "REPOSITORY", "TAURI_UPDATER_PUBKEY", "HAS_TAURI_SIGNING_PRIVATE_KEY") or k.startswith("HAS_APPLE")}
    return hashlib.sha256(json.dumps(sts, sort_keys=True).encode()).hexdigest()
def fingerprint_t34(job):
    # T35's changes taken out again: the steps must then be T34's exactly.
    import hashlib
    sts = json.loads(json.dumps(jobs.get(job, {}).get("steps", [])))
    sts = [s_ for s_ in sts if s_.get("name") != "Version from the tag"]
    for s_ in sts:
        if s_.get("id") == "pre":
            s_["env"] = {k: v for k, v in s_["env"].items() if k in ("TAG", "REPOSITORY", "TAURI_UPDATER_PUBKEY", "HAS_TAURI_SIGNING_PRIVATE_KEY") or k.startswith("HAS_APPLE")}
        if "run" in s_:
            s_["run"] = s_["run"].replace(' --config "$OUT/overlay-version.json"', "")
            # T35c (review N1): the anchored version check, back to T34's prefix match.
            s_["run"] = s_["run"].replace("          # T35c (review N1): the whole version, not a prefix (1.2.3 must not match version:1.2.34).\n", "")
            s_["run"] = s_["run"].replace("# T35c (review N1): the whole version, not a prefix (1.2.3 must not match version:1.2.34).\n", "")
            s_["run"] = s_["run"].replace(SIG_GREP, 'grep -q "version:$VERSION"')
            # v0.2.0: the signer lock keeps every platform binary of the CLI (npm 12), back to T34's darwin-only.
            s_["run"] = s_["run"].replace('# Every platform binary of the CLI stays in the lock: npm 12 refuses a lock missing an optional\n# dependency, and installs only the one matching this runner anyway.\n', "")
            s_["run"] = s_["run"].replace('k.startswith("node_modules/@tauri-apps/cli-")}', 'k.startswith("node_modules/@tauri-apps/cli-darwin-")}')
            s_["run"] = s_["run"].replace('\nif [ "$UNSIGNED_MAC_UPDATES" = true ] && { [ "$OPT_IN" != true ] || [ "$HAS_CERT" = true ]; }; then echo "the build was made for unsigned macOS updates, this job does not opt in"; exit 1; fi', "")
        if s_.get("name") == "Same signing decision as the build":
            s_["env"].pop("UNSIGNED_MAC_UPDATES", None); s_["env"].pop("OPT_IN", None)
        if s_.get("name") == "Sign the .app (Developer ID, hardened runtime)":
            s_.pop("if", None)
    return hashlib.sha256(json.dumps(sts, sort_keys=True).encode()).hexdigest()
# T34 (H1): only the upload steps changed (an exact file list instead of the folder). T35: with T35's changes taken
# out (the stamp step, overlay-version.json, the opt-in re-check, the codesign gate) the steps are T34's.
for job, want in (("build", "c68792b6194572c971b07878c0bcd7b5911f1fbcf97b8edae20e09e2f1763441"),
                  ("sign", "cb36e96f217714b01328779d0992fd199df4b27b84e5c317433a444bafee94be")):
    chk(fingerprint_t34(job) == want, f"release: the steps of the macOS job {job} changed beyond T35")
# T35: the opt-in's wiring.
chk(bj.get("outputs", {}).get("unsignedMacUpdates") == "${{ steps.pre.outputs.unsignedMacUpdates }}", "release: build does not output unsignedMacUpdates")
chk(next((s_ for s_ in bj["steps"] if s_.get("id") == "pre"), {}).get("env", {}).get("RELEASE_UNSIGNED_MAC_UPDATES") == "${{ vars.RELEASE_UNSIGNED_MAC_UPDATES }}", "release: the opt-in variable not passed to the preflight")
stamp_i = next((i for i, s_ in enumerate(bj["steps"]) if "stamp-version.py" in s_.get("run", "")), None)
npm_i = next((i for i, s_ in enumerate(bj["steps"]) if s_.get("run", "") == "npm ci"), None)
chk(stamp_i is not None and npm_i is not None and stamp_i < npm_i, "release: build does not stamp the version before npm ci and the tests")
# T35c (review N3): after the caches, whose keys hash the committed lockfiles.
cache_is = [i for i, s_ in enumerate(bj["steps"]) if str(s_.get("uses", "")).startswith(("actions/cache@", "actions/setup-node@"))]
chk(cache_is and stamp_i is not None and stamp_i > max(cache_is), "release: build stamps the version before its caches")
bws_ = jobs.get("build-windows", {}).get("steps", [])
wst = next((i for i, s_ in enumerate(bws_) if "stamp-version.py" in s_.get("run", "")), None)
wct = next((i for i, s_ in enumerate(bws_) if "cargo test" in s_.get("run", "")), None)
chk(wst is not None and wct is not None and wst < wct, "release: build-windows does not stamp the version before cargo test")
sss = sj.get("steps", [])
cs_ = next((s_ for s_ in sss if "codesign --force" in s_.get("run", "")), {})
chk(cs_.get("if") == "needs.build.outputs.sign == 'true'", "release: codesign (Developer ID) not gated on sign")
dec_ = next((s_ for s_ in sss if s_.get("name") == "Same signing decision as the build"), {})
# T35c (review N4): the raw value, compared byte for byte in the shell (an expression's == ignores case).
chk(dec_.get("env", {}).get("OPT_IN") == "${{ vars.RELEASE_UNSIGNED_MAC_UPDATES }}" and '[ "$OPT_IN" != true ]' in dec_.get("run", "") and "$UNSIGNED_MAC_UPDATES" in dec_.get("run", ""), "release: sign does not re-check the opt-in byte for byte")
# T35c (review L3): the preflight gets the explicit override for an opt-in prerelease.
chk(pre_env_.get("RELEASE_OPT_IN_PRERELEASE") == "${{ vars.RELEASE_OPT_IN_PRERELEASE }}", "release: the preflight does not get RELEASE_OPT_IN_PRERELEASE")
chk("release-preflight.sh check" in pre["run"], "release: preflight not called")
build = next(s_ for s_ in st if "tauri -- build" in s_.get("run", ""))
chk(names.index(pre.get("name")) < st.index(build), "release: build before preflight")
chk("--target universal-apple-darwin --bundles app" in build["run"], "release: not a universal .app build")
chk('--config "$OUT/overlay.json" --config "$OUT/overlay-version.json"' in build["run"], "release: overlay and overlay-version not passed")
chk(build["run"].strip().startswith("OUT=") and "npm run tauri -- build" in build["run"], "release: the macOS build does not go through npm run tauri (CFBundleVersion)")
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
chk(sorted(j for j, _ in key_steps) == ["sign", "sign-windows"], f"release: {[j for j, _ in key_steps]} see the updater key (want one step in sign, one in sign-windows)")
key_steps = [(j, s_) for j, s_ in key_steps if j == "sign"]
if key_steps:
    ks = key_steps[0][1]
    chk(ks.get("if") == "needs.build.outputs.updater == 'true'", "release: updater signing not gated on updater")
    chk(ss.index(ks) > ss.index(nt), "release: updater signing before the staple")
    chk('signer sign --app-version "$VERSION"' in ks["run"], "release: the updater artifact is not signed with --app-version")
    chk('tar -czf' in ks["run"], "release: the stapled .app is not tarred in the signing step")
    # T35c (review N1): the whole version, anchored (1.2.3 must not match version:1.2.34).
    chk(SIG_GREP in ks["run"], "release: .sig version not checked (anchored) after signing")
    signer = next(s_ for s_ in ss if "npm ci --ignore-scripts" in s_.get("run", ""))
    chk(ss.index(signer) < ss.index(ks), "release: the signer is not installed before the signing step")
clean = next(s_ for s_ in ss if "delete-keychain" in s_.get("run", ""))
chk(clean.get("if") == "always()", "release: keychain removal not in always()")
chk("cortex-notary.p8" in clean["run"], "release: .p8 not removed in always()")
chk(ss.index(clean) == len(ss) - 1, "release: cleanup is not the last step of sign")
# T30a: the four Windows jobs (docs/impl/T30-windows-release-updates.md §1).
bw, swe, bdw, sw = (jobs.get(k, {"steps": []}) for k in WIN)
AUTH = "needs.build.outputs.windowsAuthenticode == 'trusted' || needs.build.outputs.windowsAuthenticode == 'pfx'"
for k in WIN:
    chk(jobs.get(k, {}).get("runs-on") == "windows-latest", f"release: {k} not windows-latest")
chk(bw.get("needs") == "build" and bw.get("if") == "needs.build.outputs.windowsBuild == 'true'", "release: build-windows not gated on windowsBuild")
chk(swe.get("needs") == ["build", "build-windows"] and swe.get("if") == AUTH, "release: sign-windows-exe wiring")
chk(bdw.get("needs") == ["build", "sign-windows-exe"] and bdw.get("if") == AUTH, "release: bundle-windows wiring")
chk(sw.get("needs") == ["build", "bundle-windows"] and sw.get("if") == AUTH, "release: sign-windows wiring")
chk(bw.get("permissions") == {"contents": "read"} and bdw.get("permissions") == {"contents": "read"}, "release: build-windows/bundle-windows permissions must be contents: read")
chk(swe.get("permissions") == {"id-token": "write"}, "release: sign-windows-exe: only id-token: write (no checkout)")
chk(sw.get("permissions") == {"id-token": "write", "contents": "read"}, "release: sign-windows: id-token: write and contents: read only (T34 M7: it checks out the lockfile)")
for k, j in (("build-windows", bw), ("bundle-windows", bdw)):
    chk("secrets." not in json.dumps(j), f"release: {k} references a secret")
def jrun(j): return "\n".join(s_.get("run", "") for s_ in j["steps"])
for k, j in (("sign-windows-exe", swe), ("sign-windows", sw)):
    r = jrun(j)
    for bad_cmd in ("npm run", "npm test", "npx ", "cargo", "vite", "tsc", "tauri/scripts", "tauri build", "tauri bundle"):
        chk(bad_cmd not in r, f"release: {k} runs {bad_cmd.strip()}")
    chk(re.findall(r"npm ci[^\n]*", r) in ([], ["npm ci --ignore-scripts --no-audit --no-fund"]), f"release: {k} installs more than the signer with --ignore-scripts")
    for co in (s_ for s_ in j["steps"] if "actions/checkout@" in s_.get("uses", "")):
        chk(co.get("with", {}).get("sparse-checkout") == "tauri/package-lock.json", f"release: {k} checks out more than the lockfile")
    chk(any("windowsAuthenticode" in str(s_.get("env", {})) and "HAS_TRUSTED" in s_.get("env", {}) and "HAS_PFX" in s_.get("env", {}) and "$mine -ne $env:MODE" in s_.get("run", "") for s_ in j["steps"]), f"release: {k} does not re-check the Authenticode decision")
    pfx = [s_ for s_ in j["steps"] if "secrets.WINDOWS_PFX }}" in json.dumps(s_.get("env", {}))]
    chk(len(pfx) == 1 and pfx[0].get("if") == "needs.build.outputs.windowsAuthenticode == 'pfx'", f"release: {k}: the .pfx not in exactly one pfx-gated step")
    if pfx:
        chk("$env:RUNNER_TEMP" in pfx[0]["run"] and "/tr " in pfx[0]["run"] and "/td SHA256" in pfx[0]["run"], f"release: {k}: .pfx not in RUNNER_TEMP or the signature not timestamped")
    ts = [s_ for s_ in j["steps"] if "artifact-signing-action@" in s_.get("uses", "")]
    chk(len(ts) == 1 and ts[0].get("if") == "needs.build.outputs.windowsAuthenticode == 'trusted'" and ts[0]["with"].get("timestamp-rfc3161"), f"release: {k}: Trusted Signing not gated or not timestamped")
    lg = [s_ for s_ in j["steps"] if "azure/login@" in s_.get("uses", "")]
    chk(len(lg) == 1 and lg[0].get("if") == "needs.build.outputs.windowsAuthenticode == 'trusted'" and "creds" not in lg[0].get("with", {}), f"release: {k}: Azure login not OIDC-only or not gated")
    last = j["steps"][-1]
    chk(last.get("if") == "always()" and "cortex-authenticode.pfx" in last.get("run", ""), f"release: {k}: .pfx not removed in a final always() step")
# The secret-less jobs: tests before the build; NSIS without Authenticode, the .exe only with it; install check.
bws = bw["steps"]
bwi = lambda c: next((i for i, s_ in enumerate(bws) if c in s_.get("run", "")), None)
for c in ("npm test", "cargo test --locked"):
    chk(bwi(c) is not None and bwi(c) < bwi("tauri build"), f"release: build-windows: {c} not before the build")
nsis = next((s_ for s_ in bws if "--bundles nsis" in s_.get("run", "")), {})
chk(nsis.get("if") == "needs.build.outputs.windowsAuthenticode == 'none'", "release: build-windows: the unsigned installer not gated on authenticode none")
exe = next((s_ for s_ in bws if "--no-bundle" in s_.get("run", "")), {})
chk(exe.get("if") == "needs.build.outputs.windowsAuthenticode != 'none'", "release: build-windows: the .exe-only build not gated on Authenticode")
for k, j in (("build-windows", bw), ("bundle-windows", bdw)):
    chk("windows-install-check.ps1" in jrun(j), f"release: {k}: no silent install check")
    chk("overlay-windows.json" in jrun(j), f"release: {k}: the Windows overlay not used")
br = jrun(bdw)
chk("tauri bundle --ci --bundles nsis --no-sign --no-binary-patching" in br, "release: bundle-windows does not bundle without patching the signed .exe")
chk("tauri build" not in br and "cargo" not in br, "release: bundle-windows rebuilds")
chk(br.count("Get-FileHash") >= 2 and "$before -ne $after" in br, "release: bundle-windows does not compare the .exe hash")
sws = sw["steps"]
ver = next((i for i, s_ in enumerate(sws) if "verify /pa" in s_.get("run", "")), None)
wks = next((i for i, s_ in enumerate(sws) if "signer sign --app-version" in s_.get("run", "")), None)
chk(ver is not None and wks is not None and ver < wks, "release: sign-windows: no signtool verify /pa before the updater signature")
if wks is not None:
    w = sws[wks]
    chk(w.get("if") == "needs.build.outputs.windowsUpdater == 'true'", "release: sign-windows: updater signing not gated on windowsUpdater")
    chk('Contains("version:$env:VERSION")' in w["run"], "release: sign-windows: .sig version not checked")
signer_w = next((s_ for s_ in sws if "npm ci --ignore-scripts" in s_.get("run", "")), {})
chk('k.startswith("node_modules/@tauri-apps/cli-")' in signer_w.get("run", ""), "release: sign-windows: the signer lock is not the CLI and its platform binaries only")
# publish
ps = pj["steps"]
ghs = next(s_ for s_ in ps if "gh release create" in s_.get("run", ""))
chk(SIG_GREP in ghs["run"] and ghs["run"].index(SIG_GREP) < ghs["run"].index("gh release create"), "release: .sig version not checked (anchored) before gh release create")
chk("--draft" in ghs["run"], "release: not a draft")
# Auto-publish only on the exact opt-in: --draft is dropped only inside the `= true` test of RELEASE_AUTO_PUBLISH.
chk(ghs.get("env", {}).get("AUTO_PUBLISH") == "${{ vars.RELEASE_AUTO_PUBLISH }}", "release: RELEASE_AUTO_PUBLISH not wired")
chk('if [ "$AUTO_PUBLISH" = true ]; then FLAGS=""; fi' in ghs["run"] and ghs["run"].count('FLAGS=""') == 1, "release: the draft is dropped other than on RELEASE_AUTO_PUBLISH=true")
chk("--prerelease" in ghs["run"] and "PRERELEASE" in ghs["run"], "release: prerelease not wired")
lj = next(s_ for s_ in ps if "release-preflight.sh latest" in s_.get("run", ""))
chk(lj.get("if") == "needs.build.outputs.latestJson == 'true' || needs.build.outputs.windowsUpdater == 'true'", "release: latest.json not gated on an eligible platform")
chk("--darwin" in lj["run"] and "--windows" in lj["run"], "release: latest.json not called per platform")
# T30b: the prerelease rule of both systems, the merged notes, every .sig re-checked, the right Windows assets.
chk(ghs.get("env", {}).get("PRERELEASE") == "${{ needs.build.outputs.releasePrerelease }}", "release: the draft does not use releasePrerelease")
chk(bj.get("outputs", {}).get("releasePrerelease") == "${{ steps.pre.outputs.releasePrerelease }}", "release: build does not output releasePrerelease")
chk('--notes-file "$OUT/release-notes.md"' in ghs["run"], "release: the draft's notes are not release-notes.md")
chk('for SIG in "$OUT"/assets/*.sig' in ghs["run"] and ghs["run"].index("for SIG") < ghs["run"].index("gh release create"), "release: not every .sig re-checked before gh release create")
chk(any("release-preflight.sh notes" in s_.get("run", "") for s_ in ps), "release: release notes not made")
dl = {s_["with"]["name"]: s_.get("if") for s_ in ps if "download-artifact@" in s_.get("uses", "")}
chk(dl.get("windows-signed-assets") == "needs.sign-windows.result == 'success'", "release: signed Windows assets not gated on sign-windows")
chk(dl.get("windows-build") == "needs.build-windows.result == 'success' && needs.build.outputs.windowsAuthenticode == 'none'", "release: the bare .exe could be attached (windows-build not gated on authenticode none)")
chk("windows-installer" not in dl and "windows-exe-signed" not in dl, "release: an unsigned or intermediate Windows artifact is attached")
need = next((s_ for s_ in ps if "BUILD_WINDOWS" in s_.get("env", {})), {})
chk(ps and need is ps[0] and "SIGN_WINDOWS" in need.get("env", {}), "release: publish does not first check that the needed Windows jobs ran")
# T34 (H1): every upload is an exact list of files; publish keeps each artifact in its own folder, copies only
# expected names and checks the exact set before drafting.
UP = {
    "build": [["${{ runner.temp }}/release/app/Cortex Tauri.app.zip", "${{ runner.temp }}/release/app/decision.json", "${{ runner.temp }}/release/app/notes.md"]],
    "sign": [["${{ runner.temp }}/release/assets/${{ needs.build.outputs.artifact }}",
              "${{ runner.temp }}/release/assets/Cortex-${{ needs.build.outputs.version }}-universal.app.tar.gz",
              "${{ runner.temp }}/release/assets/Cortex-${{ needs.build.outputs.version }}-universal.app.tar.gz.sig"]],
    "build-windows": [["${{ runner.temp }}/release/windows/${{ needs.build.outputs.windowsArtifact }}"],
                      ["${{ runner.temp }}/release/windows/cortex-tauri.exe"]],
    "sign-windows-exe": [["${{ runner.temp }}/release/windows/cortex-tauri.exe"]],
    "bundle-windows": [["${{ runner.temp }}/release/windows/${{ needs.build.outputs.windowsArtifact }}"]],
    "sign-windows": [["${{ runner.temp }}/release/windows/${{ needs.build.outputs.windowsArtifact }}",
                      "${{ runner.temp }}/release/windows/${{ needs.build.outputs.windowsArtifact }}.sig"]],
    "publish": [],
}
for k, want in UP.items():
    ups = [s_ for s_ in jobs.get(k, {}).get("steps", []) if "upload-artifact@" in s_.get("uses", "")]
    got = [[l.strip() for l in str(s_.get("with", {}).get("path", "")).splitlines() if l.strip()] for s_ in ups]
    chk(got == want, f"release: {k} does not upload exactly {want}: {got}")
    for paths in got:
        for l in paths:
            chk("*" not in l and not re.search(r"/release/(app|assets|windows)/?$", l), f"release: {k} uploads a folder or a pattern: {l}")
bw_up = [s_.get("if") for s_ in bw["steps"] if "upload-artifact@" in s_.get("uses", "")]
chk(bw_up == ["needs.build.outputs.windowsAuthenticode == 'none'", "needs.build.outputs.windowsAuthenticode != 'none'"], f"release: build-windows uploads not gated per Authenticode mode: {bw_up}")
dls = [s_ for s_ in ps if "download-artifact@" in s_.get("uses", "")]
chk(all(s_["with"].get("path") == "${{ runner.temp }}/in/" + s_["with"]["name"] for s_ in dls) and len(dls) == 4, "release: publish does not download each artifact into its own folder")
asm = next((s_ for s_ in ps if s_.get("name") == "Assets (exact names)"), {})
chk("take signed-assets \"$ARTIFACT\"" in asm.get("run", "") and "take windows-build \"$WIN_ARTIFACT\"" in asm.get("run", ""), "release: publish does not copy the assets by exact name")
chk("cp -r" not in "\n".join(s_.get("run", "") for s_ in ps) and "/in/*" not in "\n".join(s_.get("run", "") for s_ in ps), "release: publish copies a whole artifact")
ex = next((i for i, s_ in enumerate(ps) if "release-preflight.sh assets" in s_.get("run", "")), None)
chk(ex is not None and ex == ps.index(ghs) - 1, "release: the exact asset set is not checked right before gh release create")
if ex is not None:
    env_ = ps[ex].get("env", {})
    for k, o_ in (("VERSION", "version"), ("ARTIFACT", "artifact"), ("UPDATER", "updater"), ("LATEST_JSON", "latestJson"),
                  ("WINDOWS_BUILD", "windowsBuild"), ("WINDOWS_ARTIFACT", "windowsArtifact"), ("WINDOWS_UPDATER", "windowsUpdater")):
        chk(env_.get(k) == "${{ needs.build.outputs.%s }}" % o_, f"release: the asset check does not get {k} from the build's outputs")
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

# T30 §4: the whole smoke within 60 s.
(( SECONDS <= 60 )) || no "the smoke took ${SECONDS} s (target: 60 s at most)"

if (( fail == 0 )); then
  echo "{\"smoke\":\"ok\",\"versions\":\"ok\",\"combinations\":8,\"latestJson\":\"signed+updater only\",\"sentinelsLeaked\":0,\"workflows\":\"ok\",\"t25bGolden\":${#GOLD},\"windowsCombinations\":$wruns,\"t35OptInRuns\":$t35runs,\"seconds\":$SECONDS}"
fi
exit $fail
