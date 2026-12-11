#!/bin/zsh
# T25b: the release workflow's logic, outside the workflow so it can be tested (scripts/smoke-t25b.sh).
#
#   release-preflight.sh check <out dir>
#       Checks that the tag (TAG, e.g. v0.1.1) equals the version in tauri.conf.json and in Cargo.toml, then
#       decides what this build signs from the PRESENCE of the secrets, given as booleans (HAS_<NAME>=true|false,
#       from `${{ secrets.NAME != '' }}`; the values never reach this script), and writes:
#         <out>/decision.json  version, what is signed, artifact name, prerelease, latest.json or not, notes
#         <out>/overlay.json   the `tauri build --config` overlay: `{}` unless the updater is on; with it the
#                              updater plugin config and `createUpdaterArtifacts: false` (review fix S4: the
#                              build never sees the updater key; a later step tars and signs the stapled .app)
#         <out>/notes.md       the draft release's notes
#       and, under GitHub Actions, the same decision as step outputs ($GITHUB_OUTPUT).
#   release-preflight.sh latest <out dir> <signature file>
#       Writes <out>/latest.json for the updater from decision.json and the artifact's .sig; the download URL is
#       derived from the same REPOSITORY and tag as the endpoint (review fix N8).
#
# Inputs: TAG; REPOSITORY (owner/name, `${{ github.repository }}`: the updater endpoint and the download URLs both
# come from it); HAS_APPLE_CERTIFICATE, HAS_APPLE_CERTIFICATE_PASSWORD, HAS_APPLE_SIGNING_IDENTITY (Developer ID
# signing); HAS_APPLE_API_ISSUER, HAS_APPLE_API_KEY, HAS_APPLE_API_KEY_P8 (notarization, only after signing);
# HAS_TAURI_SIGNING_PRIVATE_KEY and the repository variable TAURI_UPDATER_PUBKEY (a public key: updater signing).
# The updater is on only for a signed AND notarized build (review fix S3): an unsigned build gets no updater
# config, no key and no updater artifact, so no installed Cortex can ever be offered it.
# TAURI_CONF and CARGO_TOML override the files (the smoke's fixtures). No secret value is read, printed or written.
set -euo pipefail
here=${0:A:h}
TAURI_CONF=${TAURI_CONF:-$here/../src-tauri/tauri.conf.json}
CARGO_TOML=${CARGO_TOML:-$here/../src-tauri/Cargo.toml}
UNSIGNED_NOTE='Unsigned build: not for distribution'

die() { print -u2 -r -- "release-preflight: $*"; exit 1 }
yes() { [[ ${(P)1:-false} == true ]] }

cmd=${1:-}
out=${2:-}
[[ -n $cmd && -n $out ]] || die "usage: release-preflight.sh check <out dir> | latest <out dir> <signature file>"
mkdir -p -- $out

case $cmd in
check)
  tag=${TAG:-}
  [[ $tag =~ '^v[0-9]+\.[0-9]+\.[0-9]+$' ]] || die "the tag must be vX.Y.Z, got '${tag}'"
  repo=${REPOSITORY:-}
  [[ $repo =~ '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$' ]] || die "REPOSITORY must be owner/name, got '${repo}'"
  ENDPOINT="https://github.com/$repo/releases/latest/download/latest.json"
  [[ -r $TAURI_CONF ]] || die "missing $TAURI_CONF"
  [[ -r $CARGO_TOML ]] || die "missing $CARGO_TOML"
  conf=$(/usr/bin/env python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("version",""))' $TAURI_CONF)
  # The [package] version: the first `version = "…"` before any other section.
  cargo=$(/usr/bin/awk '/^\[/{ if (seen) exit; if ($0=="[package]") seen=1; next } seen && /^version *=/ { gsub(/.*= *"|".*/, ""); print; exit }' $CARGO_TOML)
  want=${tag#v}
  if [[ $conf != $want || $cargo != $want ]]; then
    die "version mismatch: tag $tag, tauri.conf.json ${conf:-none}, Cargo.toml ${cargo:-none}"
  fi

  sign=false; notarize=false; updater=false
  yes HAS_APPLE_CERTIFICATE && yes HAS_APPLE_CERTIFICATE_PASSWORD && yes HAS_APPLE_SIGNING_IDENTITY && sign=true
  [[ $sign == true ]] && yes HAS_APPLE_API_ISSUER && yes HAS_APPLE_API_KEY && yes HAS_APPLE_API_KEY_P8 && notarize=true
  yes HAS_TAURI_SIGNING_PRIVATE_KEY && [[ -n ${TAURI_UPDATER_PUBKEY:-} ]] && updater=true
  # A build is «signed» only when it is signed AND notarized; anything less is labelled unsigned.
  unsigned=true
  [[ $sign == true && $notarize == true ]] && unsigned=false
  # Review fix (S3): never the updater for an unsigned build (no overlay, no key, no tar.gz/.sig).
  [[ $updater == true && $unsigned == true ]] && updater=false
  # No latest.json without updater signing, and never for an unsigned build.
  latest=false
  [[ $updater == true && $unsigned == false ]] && latest=true

  /usr/bin/env python3 -I - $out $want $tag $sign $notarize $updater $unsigned $latest $ENDPOINT "$UNSIGNED_NOTE" $repo <<'PY'
import json, os, sys
out, version, tag, sign, notarize, updater, unsigned, latest, endpoint, note, repo = sys.argv[1:]
b = lambda s: s == "true"
artifact = f"Cortex-{version}-universal{'-UNSIGNED' if b(unsigned) else ''}.zip"
notes = (note + ".\n\n" if b(unsigned) else "") + f"Cortex {version} for macOS (universal: Apple silicon and Intel).\n"
decision = {
    "tag": tag, "version": version, "repository": repo, "endpoint": endpoint,
    "sign": b(sign), "notarize": b(notarize), "updater": b(updater),
    "unsigned": b(unsigned), "prerelease": b(unsigned), "latestJson": b(latest),
    "artifact": artifact,
    "updaterArtifact": f"Cortex-{version}-universal.app.tar.gz" if b(updater) else None,
}
overlay = {}
if b(updater):
    overlay = {
        "bundle": {"createUpdaterArtifacts": False},
        "plugins": {"updater": {"pubkey": os.environ["TAURI_UPDATER_PUBKEY"], "endpoints": [endpoint]}},
    }
json.dump(decision, open(os.path.join(out, "decision.json"), "w"), indent=2)
json.dump(overlay, open(os.path.join(out, "overlay.json"), "w"), indent=2)
open(os.path.join(out, "notes.md"), "w").write(notes)
gh = os.environ.get("GITHUB_OUTPUT")
if gh:
    with open(gh, "a") as f:
        for k in ["version", "sign", "notarize", "updater", "unsigned", "prerelease", "latestJson", "artifact"]:
            v = decision[k]
            f.write(f"{k}={str(v).lower() if isinstance(v, bool) else v}\n")
print(json.dumps({k: decision[k] for k in ["version", "sign", "notarize", "updater", "unsigned", "latestJson", "artifact"]}))
PY
  ;;
latest)
  sig=${3:-}
  [[ -r $sig && -r $out/decision.json ]] || die "usage: release-preflight.sh latest <out dir> <signature file>"
  /usr/bin/env python3 -I - $out $sig <<'PY'
import datetime, json, os, sys
out, sig = sys.argv[1:]
d = json.load(open(os.path.join(out, "decision.json")))
if not d["latestJson"]:
    sys.exit("release-preflight: this build gets no latest.json (unsigned or no updater key)")
base = f"https://github.com/{d['repository']}/releases/download/{d['tag']}"
plat = {"signature": open(sig).read().strip(), "url": f"{base}/{d['updaterArtifact']}"}
notes = open(os.path.join(out, "notes.md")).read().strip()
now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
doc = {"version": d["version"], "notes": notes, "pub_date": now,
       "platforms": {k: plat for k in ["darwin-aarch64", "darwin-x86_64", "darwin-aarch64-app", "darwin-x86_64-app"]}}
json.dump(doc, open(os.path.join(out, "latest.json"), "w"), indent=2)
print("latest.json written for " + d["version"])
PY
  ;;
*) die "unknown command '$cmd'" ;;
esac
