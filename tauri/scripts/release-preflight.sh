#!/bin/zsh
# T25b: the release workflow's logic, outside the workflow so it can be tested (scripts/smoke-t25b.sh).
#
#   release-preflight.sh check <out dir>
#       Checks that the tag (TAG, e.g. v0.2.0) is vMAJOR.MINOR.PATCH (T35: the app's version comes from the tag,
#       the committed versions are no longer compared with it), then decides what this build signs from the PRESENCE of the secrets, given as booleans (HAS_<NAME>=true|false,
#       from `${{ secrets.NAME != '' }}`; the values never reach this script), and writes:
#         <out>/decision.json  version, what is signed, artifact name, prerelease, latest.json or not, notes
#         <out>/overlay.json   the `tauri build --config` overlay: `{}` unless the updater is on; with it the
#                              updater plugin config and `createUpdaterArtifacts: false` (review fix S4: the
#                              build never sees the updater key; a later step tars and signs the stapled .app)
#         <out>/notes.md       the draft release's notes
#         <out>/overlay-version.json  (T35) `{"version": "X.Y.Z"}` from the tag, passed to `tauri build` too
#       and, under GitHub Actions, the same decision as step outputs ($GITHUB_OUTPUT).
#       T30b: all of the above stays byte-identical. decision.json gains, after the macOS keys, a `windows` object
#       (build, authenticode none|pfx|trusted, updater, unsigned, artifact, updaterArtifact, notes) and
#       `releasePrerelease` (true when any platform is unsigned); the step outputs gain the Windows decision after
#       the macOS ones; and two more files are written:
#         <out>/overlay-windows.json  the Windows `tauri build --config` overlay: `{}` when Windows is not built;
#                                     else NSIS per user and icons/icon.ico, plus the updater (installMode
#                                     passive, `createUpdaterArtifacts: false`) only for a fully signed build
#         <out>/release-notes.md      the draft's notes: notes.md, then the Windows paragraph
#   release-preflight.sh latest <out dir> [--darwin <sig>] [--windows <sig>]
#       Writes <out>/latest.json for the updater from decision.json and each platform's .sig: the macOS keys
#       (darwin-aarch64, darwin-x86_64, darwin-aarch64-app, darwin-x86_64-app) only if macOS is eligible, the
#       Windows keys (windows-x86_64, windows-x86_64-nsis) only if Windows is. A signature for a platform that is
#       not eligible, or an eligible platform without one, is refused; with no eligible platform nothing is
#       written. The T25b form `latest <out dir> <sig>` means `--darwin <sig>`. The download URLs are derived
#       from the same REPOSITORY and tag as the endpoint (review fix N8).
#   release-preflight.sh notes <out dir>
#       (T30b) Writes <out>/release-notes.md from decision.json and notes.md: the publish job's draft notes.
#   release-preflight.sh assets <out dir> <assets dir>
#       (T34, H1) Fails unless <assets dir> holds exactly the draft's files (names and count, regular files):
#       the macOS artifact, its updater .tar.gz + .sig, the Windows installer, its .sig, latest.json, each only
#       when decision.json says so; and unless decision.json agrees with the build job's outputs, given as
#       VERSION, ARTIFACT, UPDATER, LATEST_JSON, WINDOWS_BUILD, WINDOWS_ARTIFACT, WINDOWS_UPDATER.
#
# Inputs: TAG; REPOSITORY (owner/name, `${{ github.repository }}`: the updater endpoint and the download URLs both
# come from it); HAS_APPLE_CERTIFICATE, HAS_APPLE_CERTIFICATE_PASSWORD, HAS_APPLE_SIGNING_IDENTITY (Developer ID
# signing); HAS_APPLE_API_ISSUER, HAS_APPLE_API_KEY, HAS_APPLE_API_KEY_P8 (notarization, only after signing);
# HAS_TAURI_SIGNING_PRIVATE_KEY and the repository variable TAURI_UPDATER_PUBKEY (a public key: updater signing).
# The updater is on only for a signed AND notarized build (review fix S3): an unsigned build gets no updater
# config, no key and no updater artifact, so no installed Cortex can ever be offered it.
# T30b, Windows (docs/impl/T30-windows-release-updates.md §0, §2): RELEASE_WINDOWS (`vars.RELEASE_WINDOWS`; `false`
# skips Windows, `true` builds it even unsigned, unset builds it only with Authenticode: T34, L14); Authenticode `trusted` from HAS_AZURE_TENANT_ID, HAS_AZURE_CLIENT_ID, HAS_AZURE_SUBSCRIPTION_ID and
# HAS_TRUSTED_SIGNING_ENDPOINT, HAS_TRUSTED_SIGNING_ACCOUNT, HAS_TRUSTED_SIGNING_PROFILE (the variables' presence),
# `pfx` from HAS_WINDOWS_PFX and HAS_WINDOWS_PFX_PASSWORD; both complete → it fails, whatever RELEASE_WINDOWS says.
# The Windows updater needs Authenticode, the updater key and TAURI_UPDATER_PUBKEY, as macOS needs Developer ID and
# notarization: an unsigned installer is never offered to an installed app (§0.4).
# T35 (docs/impl/T35-updates-in-about.md §1): RELEASE_UNSIGNED_MAC_UPDATES (`vars.…`; only the exact value `true`
# counts) amends S3 for macOS only: with no Developer ID signing at all and the updater key + TAURI_UPDATER_PUBKEY,
# the ad-hoc build gets the updater (overlay with `plugins.cortex.unsignedMacUpdates`, the .app.tar.gz + .sig, the
# macOS keys of latest.json), its draft is not a prerelease (GitHub's releases/latest must find it once Francesco
# publishes it) and its notes say «Not Apple-signed». decision.json gains `unsignedMacUpdates` after the T30b keys,
# the step outputs gain it last. Windows is unaffected: its updater still needs Authenticode.
# T35c (review L3): the opt-in plus an unsigned Windows installer (a prerelease draft) fails, unless the variable
# RELEASE_OPT_IN_PRERELEASE is exactly `true` (then only the warning).
# TAURI_CONF overrides the file (the smoke's fixtures; CARGO_TOML is no longer read). No secret value is read,
# printed or written.
set -euo pipefail
here=${0:A:h}
TAURI_CONF=${TAURI_CONF:-$here/../src-tauri/tauri.conf.json}
UNSIGNED_NOTE='Unsigned build: not for distribution'
UNSIGNED_UPDATES_NOTE='Not Apple-signed (ad-hoc build), not for distribution: the first install needs «Open Anyway» in System Settings › Privacy & Security; later updates arrive in the app, verified by the Tauri updater key; each update changes the app'"'"'s ad-hoc code identity, so macOS may ask again for Keychain access (MCP secrets) and for folder or automation permissions'
WINDOWS_UNSIGNED_NOTE='Windows installer unsigned: not for distribution'

die() { print -u2 -r -- "release-preflight: $*"; exit 1 }
yes() { [[ ${(P)1:-false} == true ]] }

cmd=${1:-}
out=${2:-}
[[ -n $cmd && -n $out ]] || die "usage: release-preflight.sh check <out dir> | latest <out dir> [--darwin <sig>] [--windows <sig>] | notes <out dir> | assets <out dir> <assets dir>"
mkdir -p -- $out

case $cmd in
check)
  tag=${TAG:-}
  # T35: the version comes from the tag: digits only, no leading zeros, no suffix.
  [[ $tag =~ '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' ]] || die "the tag must be vMAJOR.MINOR.PATCH (e.g. v0.2.0), got '${tag}'"
  repo=${REPOSITORY:-}
  [[ $repo =~ '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$' ]] || die "REPOSITORY must be owner/name, got '${repo}'"
  ENDPOINT="https://github.com/$repo/releases/latest/download/latest.json"
  [[ -r $TAURI_CONF ]] || die "missing $TAURI_CONF"
  want=${tag#v}

  sign=false; notarize=false; updater=false
  yes HAS_APPLE_CERTIFICATE && yes HAS_APPLE_CERTIFICATE_PASSWORD && yes HAS_APPLE_SIGNING_IDENTITY && sign=true
  [[ $sign == true ]] && yes HAS_APPLE_API_ISSUER && yes HAS_APPLE_API_KEY && yes HAS_APPLE_API_KEY_P8 && notarize=true
  yes HAS_TAURI_SIGNING_PRIVATE_KEY && [[ -n ${TAURI_UPDATER_PUBKEY:-} ]] && updater=true
  # A build is «signed» only when it is signed AND notarized; anything less is labelled unsigned.
  unsigned=true
  [[ $sign == true && $notarize == true ]] && unsigned=false
  # T35: the opt-in for an ad-hoc macOS build (no Developer ID signing at all) with the updater key.
  umac=false
  [[ ${RELEASE_UNSIGNED_MAC_UPDATES:-} == true && $sign == false && $updater == true ]] && umac=true
  # Review fix (S3): never the updater for an unsigned build (no overlay, no key, no tar.gz/.sig), unless T35's opt-in.
  [[ $updater == true && $unsigned == true && $umac == false ]] && updater=false
  # No latest.json without updater signing, and never for an unsigned build without the opt-in.
  latest=false
  [[ $updater == true && ( $unsigned == false || $umac == true ) ]] && latest=true

  # T30b: Windows. Both Authenticode modes complete is a configuration error, refused before anything is written.
  trusted=false; pfx=false
  yes HAS_AZURE_TENANT_ID && yes HAS_AZURE_CLIENT_ID && yes HAS_AZURE_SUBSCRIPTION_ID && yes HAS_TRUSTED_SIGNING_ENDPOINT \
    && yes HAS_TRUSTED_SIGNING_ACCOUNT && yes HAS_TRUSTED_SIGNING_PROFILE && trusted=true
  yes HAS_WINDOWS_PFX && yes HAS_WINDOWS_PFX_PASSWORD && pfx=true
  if [[ $trusted == true && $pfx == true ]]; then
    die "two Authenticode modes configured: Azure Trusted Signing (AZURE_*, TRUSTED_SIGNING_*) and a .pfx (WINDOWS_PFX*); keep one"
  fi
  # T34 (L14): unset → Windows only with Authenticode (an unsigned installer would make every draft a
  # prerelease and freeze the macOS updater); `true` builds it unsigned on purpose; `false` never.
  wbuild=false
  case ${RELEASE_WINDOWS:-} in
    true) wbuild=true ;;
    false) ;;
    *) [[ $trusted == true || $pfx == true ]] && wbuild=true ;;
  esac
  wauth=none
  if [[ $wbuild == true ]]; then
    [[ $trusted == true ]] && wauth=trusted
    [[ $pfx == true ]] && wauth=pfx
  fi
  # §0.4: never the updater for an unsigned installer either.
  wupdater=false
  [[ $wauth != none ]] && yes HAS_TAURI_SIGNING_PRIVATE_KEY && [[ -n ${TAURI_UPDATER_PUBKEY:-} ]] && wupdater=true
  wunsigned=false
  [[ $wbuild == true && $wauth == none ]] && wunsigned=true
  # T35c (review L3): the opt-in with an unsigned Windows installer makes the draft a prerelease, which GitHub's
  # releases/latest ignores: the installed Macs would never see it. Refused unless RELEASE_OPT_IN_PRERELEASE is `true`.
  if [[ $umac == true && $wunsigned == true && ${RELEASE_OPT_IN_PRERELEASE:-} != true ]]; then
    die "RELEASE_UNSIGNED_MAC_UPDATES=true with an unsigned Windows installer (RELEASE_WINDOWS=true, no Authenticode) makes the draft a prerelease, which installed apps never see: set RELEASE_WINDOWS to false or unset, or the variable RELEASE_OPT_IN_PRERELEASE=true to build it anyway"
  fi

  /usr/bin/env python3 -I - $out $want $tag $sign $notarize $updater $unsigned $latest $ENDPOINT "$UNSIGNED_NOTE" $repo \
    $wbuild $wauth $wupdater $wunsigned "$WINDOWS_UNSIGNED_NOTE" $TAURI_CONF $umac "$UNSIGNED_UPDATES_NOTE" <<'PY'
import json, os, sys
(out, version, tag, sign, notarize, updater, unsigned, latest, endpoint, note, repo,
 wbuild, wauth, wupdater, wunsigned, wnote, conf, umac, unote) = sys.argv[1:]
b = lambda s: s == "true"
artifact = f"Cortex-{version}-universal{'-UNSIGNED' if b(unsigned) else ''}.zip"
# T35: the opt-in's notes say «Not Apple-signed» instead of the unsigned line.
notes = ((unote if b(umac) else note) + ".\n\n" if b(unsigned) else "") + f"Cortex {version} for macOS (universal: Apple silicon and Intel).\n"
decision = {
    "tag": tag, "version": version, "repository": repo, "endpoint": endpoint,
    "sign": b(sign), "notarize": b(notarize), "updater": b(updater),
    # T35: the opt-in's draft is not a prerelease, so releases/latest finds it once published.
    "unsigned": b(unsigned), "prerelease": b(unsigned) and not b(umac), "latestJson": b(latest),
    "artifact": artifact,
    "updaterArtifact": f"Cortex-{version}-universal.app.tar.gz" if b(updater) else None,
}
overlay = {}
if b(updater):
    overlay = {
        "bundle": {"createUpdaterArtifacts": False},
        "plugins": {"updater": {"pubkey": os.environ["TAURI_UPDATER_PUBKEY"], "endpoints": [endpoint]}},
    }
    if b(umac):
        # T35: what About says («Updates from GitHub (not Apple-signed)»).
        overlay["plugins"]["cortex"] = {"unsignedMacUpdates": True}
# T30b: Windows, after every macOS key (those stay byte-identical).
win = {
    "build": b(wbuild), "authenticode": wauth, "updater": b(wupdater), "unsigned": b(wunsigned),
    "artifact": f"Cortex-{version}-x64-setup{'-UNSIGNED' if b(wunsigned) else ''}.exe" if b(wbuild) else None,
    "updaterArtifact": f"Cortex-{version}-x64-setup.exe" if b(wupdater) else None,
    "notes": ((wnote + ".\n\n" if b(wunsigned) else "") + f"Cortex {version} for Windows (x64, installed per user).\n")
    if b(wbuild) else None,
}
decision["windows"] = win
decision["releasePrerelease"] = decision["prerelease"] or win["unsigned"]
decision["unsignedMacUpdates"] = b(umac)
if b(umac) and decision["releasePrerelease"]:
    print("release-preflight: warning: the unsigned Windows installer makes this draft a prerelease: installed apps "
          "will not see the macOS update (set RELEASE_WINDOWS to false or unset)", file=sys.stderr)
woverlay = {}
if win["build"]:
    icons = list(json.load(open(conf)).get("bundle", {}).get("icon", []))
    if "icons/icon.ico" not in icons:
        icons.append("icons/icon.ico")
    # T35: the version from the tag, as overlay-version.json gives it to the macOS build.
    woverlay = {"version": version, "bundle": {"targets": ["nsis"], "icon": icons, "windows": {"nsis": {"installMode": "currentUser"}}}}
    if win["updater"]:
        woverlay["bundle"]["createUpdaterArtifacts"] = False
        woverlay["plugins"] = {"updater": {"pubkey": os.environ["TAURI_UPDATER_PUBKEY"], "endpoints": [endpoint],
                                           "windows": {"installMode": "passive"}}}
json.dump(decision, open(os.path.join(out, "decision.json"), "w"), indent=2)
json.dump(overlay, open(os.path.join(out, "overlay.json"), "w"), indent=2)
open(os.path.join(out, "notes.md"), "w").write(notes)
json.dump(woverlay, open(os.path.join(out, "overlay-windows.json"), "w"), indent=2)
open(os.path.join(out, "release-notes.md"), "w").write(notes + ("\n" + win["notes"] if win["notes"] else ""))
json.dump({"version": version}, open(os.path.join(out, "overlay-version.json"), "w"), indent=2)
gh = os.environ.get("GITHUB_OUTPUT")
if gh:
    val = lambda v: "" if v is None else str(v).lower() if isinstance(v, bool) else v
    with open(gh, "a") as f:
        for k in ["version", "sign", "notarize", "updater", "unsigned", "prerelease", "latestJson", "artifact"]:
            v = decision[k]
            f.write(f"{k}={str(v).lower() if isinstance(v, bool) else v}\n")
        for k in ["build", "authenticode", "updater", "unsigned", "artifact", "updaterArtifact"]:
            f.write(f"windows{k[0].upper()}{k[1:]}={val(win[k])}\n")
        f.write(f"windowsOverlay={json.dumps(woverlay, separators=(',', ':'))}\n")
        f.write(f"releasePrerelease={val(decision['releasePrerelease'])}\n")
        f.write(f"unsignedMacUpdates={val(decision['unsignedMacUpdates'])}\n")
print(json.dumps({k: decision[k] for k in ["version", "sign", "notarize", "updater", "unsigned", "latestJson", "artifact"]}))
PY
  ;;
latest)
  # T30b: `latest <out> [--darwin <sig>] [--windows <sig>]`; the T25b form `latest <out> <sig>` is `--darwin <sig>`.
  usage="usage: release-preflight.sh latest <out dir> [--darwin <sig>] [--windows <sig>]"
  darwin=""; windows=""
  if (( $# == 3 )) && [[ $3 != --* ]]; then
    darwin=$3
  else
    shift 2
    while (( $# )); do
      case $1 in
        --darwin) (( $# >= 2 )) || die $usage; darwin=$2; shift 2 ;;
        --windows) (( $# >= 2 )) || die $usage; windows=$2; shift 2 ;;
        *) die $usage ;;
      esac
    done
  fi
  [[ -r $out/decision.json ]] || die $usage
  [[ -n $darwin || -n $windows ]] || die $usage
  [[ -z $darwin || -r $darwin ]] || die "no signature file '$darwin'"
  [[ -z $windows || -r $windows ]] || die "no signature file '$windows'"
  /usr/bin/env python3 -I - $out "$darwin" "$windows" <<'PY'
import datetime, json, os, sys
out, darwin, windows = sys.argv[1:]
d = json.load(open(os.path.join(out, "decision.json")))
w = d.get("windows") or {}
mac_ok, win_ok = bool(d["latestJson"]), bool(w.get("updater"))
if not mac_ok and not win_ok:
    sys.exit("release-preflight: this build gets no latest.json (unsigned or no updater key)")
if darwin and not mac_ok:
    sys.exit("release-preflight: macOS gets no latest.json entry (unsigned or no updater key)")
if windows and not win_ok:
    sys.exit("release-preflight: Windows gets no latest.json entry (no Authenticode or no updater key)")
if mac_ok and not darwin:
    sys.exit("release-preflight: macOS is eligible: give its signature with --darwin")
if win_ok and not windows:
    sys.exit("release-preflight: Windows is eligible: give its signature with --windows")
base = f"https://github.com/{d['repository']}/releases/download/{d['tag']}"
platforms = {}
if mac_ok:
    plat = {"signature": open(darwin).read().strip(), "url": f"{base}/{d['updaterArtifact']}"}
    platforms.update({k: plat for k in ["darwin-aarch64", "darwin-x86_64", "darwin-aarch64-app", "darwin-x86_64-app"]})
if win_ok:
    plat = {"signature": open(windows).read().strip(), "url": f"{base}/{w['updaterArtifact']}"}
    platforms.update({k: plat for k in ["windows-x86_64", "windows-x86_64-nsis"]})
notes = open(os.path.join(out, "notes.md")).read()
if win_ok and w.get("notes"):
    notes += "\n" + w["notes"]
now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
doc = {"version": d["version"], "notes": notes.strip(), "pub_date": now, "platforms": platforms}
json.dump(doc, open(os.path.join(out, "latest.json"), "w"), indent=2)
print("latest.json written for " + d["version"] + (" (" + ", ".join(sorted(platforms)) + ")" if win_ok else ""))
PY
  ;;
assets)
  # T34 (H1): the draft's exact asset set, checked right before `gh release create`.
  adir=${3:-}
  [[ -r $out/decision.json && -n $adir && -d $adir ]] || die "usage: release-preflight.sh assets <out dir> <assets dir>"
  for v in VERSION ARTIFACT UPDATER LATEST_JSON WINDOWS_BUILD WINDOWS_ARTIFACT WINDOWS_UPDATER; do
    [[ -v $v ]] || die "assets: $v missing (the build job's outputs)"
  done
  /usr/bin/env python3 -I - $out $adir <<'PY'
import json, os, sys
out, adir = sys.argv[1:]
d = json.load(open(os.path.join(out, "decision.json")))
w = d.get("windows") or {}
e = os.environ
b = lambda v: str(v).lower()
# decision.json travels with the build's artifact: it must say what the build job's outputs say.
got = {"VERSION": d["version"], "ARTIFACT": d["artifact"], "UPDATER": b(d["updater"]),
       "LATEST_JSON": b(d["latestJson"]), "WINDOWS_BUILD": b(bool(w.get("build"))),
       "WINDOWS_ARTIFACT": w.get("artifact") or "", "WINDOWS_UPDATER": b(bool(w.get("updater")))}
for k, v in got.items():
    if e[k] != v:
        sys.exit(f"release-preflight: decision.json says {k}={v}, the build said {e[k]}")
want = {d["artifact"]}
if d["updater"]:
    want |= {d["updaterArtifact"], d["updaterArtifact"] + ".sig"}
if w.get("build"):
    want.add(w["artifact"])
if w.get("updater"):
    want.add(w["updaterArtifact"] + ".sig")
if d["latestJson"] or w.get("updater"):
    want.add("latest.json")
have = set(os.listdir(adir))
bad = [n for n in sorted(have & want) if os.path.islink(os.path.join(adir, n)) or not os.path.isfile(os.path.join(adir, n))]
if have != want or bad:
    sys.exit("release-preflight: the assets are not the expected set:"
             + (f" unexpected {sorted(have - want)}" if have - want else "")
             + (f" missing {sorted(want - have)}" if want - have else "")
             + (f" not regular files {bad}" if bad else ""))
print(f"assets: {len(want)} files: " + ", ".join(sorted(want)))
PY
  ;;
notes)
  [[ -r $out/decision.json && -r $out/notes.md ]] || die "usage: release-preflight.sh notes <out dir> (with decision.json and notes.md)"
  /usr/bin/env python3 -I - $out <<'PY'
import json, os, sys
out = sys.argv[1]
w = json.load(open(os.path.join(out, "decision.json"))).get("windows") or {}
notes = open(os.path.join(out, "notes.md")).read()
open(os.path.join(out, "release-notes.md"), "w").write(notes + ("\n" + w["notes"] if w.get("notes") else ""))
PY
  ;;
*) die "unknown command '$cmd'" ;;
esac
