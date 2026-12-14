#!/bin/zsh
# T25a smoke: in-app updates against a loopback server, with a THROWAWAY key. /tmp only:
# CORTEX_DATA_DIR=/tmp/cortex-tauri-t25a, fake HOME in /tmp, the key pair, artifacts and server in
# /tmp/cortex-t25a (never in the repo). The Tauri CLI signer makes the key pair and signs a fake
# artifact (`--app-version 0.1.1`); a python3 HTTP server on 127.0.0.1 serves `latest.json` (0.1.1)
# and the artifact: the FIRST artifact request gets a tampered copy (one byte flipped), the next ones
# the intact copy. The debug build reads the updater config from CORTEX_UPDATER_CONFIG (ignored by
# release builds). The WebView (`src/shell/smokeUpdates.ts`): the check runs by itself after the paint,
# 3 s with no click downloads nothing, Install → refused, Install → verified and recorded (debug
# builds never install). Rust waits for the app's own start-up writes to settle, then compares the data
# folder's file hashes from before the first check to the end.
# Final line: {"smoke":"ok","found":"0.1.1","installedWithoutClick":false,"tamperedRefused":true,
# "validVerified":true,"dataChanged":false}. No real network: the only server is on 127.0.0.1.
# Review fix (N1): two more runs serve an INTACT artifact with a signature that must still be refused:
# `wrong-key` (signed by a second throwaway key) and `version-mismatch` (signed with `--app-version
# 0.1.0`, announced as 0.1.1: the replay/downgrade case `requireSignedVersion` exists for). Both Install
# clicks are refused and nothing is recorded: {"smoke":"ok","variant":"…","found":"0.1.1",
# "refusedTwice":true,"recorded":0,"dataChanged":false}.
# T35 (I34, docs/impl/T35-updates-in-about.md): Install is now Download, and a verified update is KEPT on disk in
# CORTEX_UPDATE_DIR (debug builds only; here /tmp/cortex-t25a/stage-*, outside the data folder) for Restart now /
# Later. Runs: the default one (tampered refused, intact verified and kept, Later), `wrong-key` and
# `version-mismatch` (refused twice, nothing kept), `cancel` (a slow 2 MB artifact: Cancel mid-download → «Update
# available» with nothing kept; Download again; Restart now → the recorder), and three launches with the update the
# default run kept (no server): `launch` (verified again and recorded before the window), `launch-tampered` (one
# byte flipped, its sha256 in update.json updated so only the signature can refuse it: deleted, not recorded) and
# `launch-old` (its manifest says 0.1.0, not newer than the app: deleted).
# T35c: `launch-older` (0.0.9, strictly older: deleted; review N6) and `launch-other-bundle` (update.json names another
# copy's bundle: left alone; review M1). The instance lock is held in every run (the launch installs only then).
set -u
cd "${0:A:h}/.."
BIN=src-tauri/target/debug/cortex-tauri
[[ -x $BIN ]] || { echo "missing $BIN: npm run tauri build -- --debug --no-bundle"; exit 2 }

PID=3F2504E0-4F89-11D3-9A0C-0305E82C3301
D=/tmp/cortex-tauri-t25a
H=/tmp/cortex-tauri-t25a-home
W=/tmp/cortex-t25a
ERR=/tmp/cortex-tauri-t25a.stderr
rm -rf $W && mkdir -p $W/www && chmod 700 $W

# A fresh data folder and HOME for each run.
fresh_data() {
rm -rf $D $H && mkdir -p $D/areas/alfa $H
print -r -- "# alfa" > $D/areas/alfa/README.md
cat > $D/projects.json <<JSON
{
  "projects" : [
    {
      "dateAdded" : "2026-11-02T09:15:00Z",
      "id" : "$PID",
      "name" : "alfa",
      "rootPath" : "${D//\//\\/}\/areas\/alfa"
    }
  ],
  "version" : 1
}
JSON
}

fail=0
# 1. The throwaway key pair and the signed artifact (output to files in $W only: no key in the logs).
npx --no-install tauri signer generate --ci -p "" -w $W/key -f > $W/generate.log 2>&1 || { echo "  FAILED: signer generate (log in $W)"; exit 1 }
head -c 200000 /dev/urandom > $W/www/Cortex.app.tar.gz
npx --no-install tauri signer sign -f $W/key -p "" --app-version 0.1.1 $W/www/Cortex.app.tar.gz > $W/sign.log 2>&1 || { echo "  FAILED: signer sign (log in $W)"; exit 1 }
# T35: the `cancel` run's artifact: 2 MB, served slowly (progress is reported every 256 KB).
head -c 2000000 /dev/urandom > $W/www/slow.tar.gz
npx --no-install tauri signer sign -f $W/key -p "" --app-version 0.1.1 $W/www/slow.tar.gz >> $W/sign.log 2>&1 || { echo "  FAILED: signer sign (slow)"; exit 1 }
# The variants' signatures, over the same intact bytes: another key; the right key for 0.1.0.
mkdir -p $W/other
npx --no-install tauri signer generate --ci -p "" -w $W/other/key -f > $W/other/generate.log 2>&1 || { echo "  FAILED: signer generate (other key)"; exit 1 }
cp $W/www/Cortex.app.tar.gz $W/other/wrong-key.tar.gz
cp $W/www/Cortex.app.tar.gz $W/other/version-mismatch.tar.gz
npx --no-install tauri signer sign -f $W/other/key -p "" --app-version 0.1.1 $W/other/wrong-key.tar.gz > $W/other/sign.log 2>&1 || { echo "  FAILED: signer sign (other key)"; exit 1 }
npx --no-install tauri signer sign -f $W/key -p "" --app-version 0.1.0 $W/other/version-mismatch.tar.gz >> $W/other/sign.log 2>&1 || { echo "  FAILED: signer sign (0.1.0)"; exit 1 }
/usr/bin/python3 -I - $W/www/Cortex.app.tar.gz $W/www/tampered.tar.gz <<'PY'
import sys
data = bytearray(open(sys.argv[1], "rb").read())
data[len(data) // 2] ^= 0x01
open(sys.argv[2], "wb").write(bytes(data))
PY
SHA=$(shasum -a 256 $W/www/Cortex.app.tar.gz | cut -d' ' -f1)
SLOW_SHA=$(shasum -a 256 $W/www/slow.tar.gz | cut -d' ' -f1)

# 2. The loopback server (port chosen by the OS, written to a file).
cat > $W/server.py <<'PY'
import http.server, json, os, sys, threading, time
W = sys.argv[1]
mode = sys.argv[2] if len(sys.argv) > 2 else "tamper"
www = os.path.join(W, "www")
sig_file = (os.path.join(www, "Cortex.app.tar.gz.sig") if mode == "tamper"
            else os.path.join(www, "slow.tar.gz.sig") if mode == "cancel"
            else os.path.join(W, "other", mode + ".tar.gz.sig"))
sig = open(sig_file).read().strip()
log = open(os.path.join(W, "requests.log"), "a", buffering=1)
served = {"artifact": 0}
lock = threading.Lock()
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass
    def send(self, body, ctype):
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def do_GET(self):
        log.write(self.path + "\n")
        port = self.server.server_address[1]
        if self.path == "/latest.json":
            url = f"http://127.0.0.1:{port}/Cortex.app.tar.gz"
            plat = {"signature": sig, "url": url}
            body = json.dumps({
                "version": "0.1.1",
                "notes": "Fixes and **improvements**:\n\n- one\n- two",
                "pub_date": "2026-12-10T18:00:00Z",
                "platforms": {k: plat for k in ["darwin-aarch64", "darwin-x86_64", "darwin-aarch64-app", "darwin-x86_64-app"]},
            }).encode()
            return self.send(body, "application/json")
        if self.path == "/Cortex.app.tar.gz":
            with lock:
                served["artifact"] += 1
                first = served["artifact"] == 1
            if mode == "cancel":
                # T35: slowly, in 64 KB pieces, so Cancel lands mid-download.
                body = open(os.path.join(www, "slow.tar.gz"), "rb").read()
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                try:
                    for i in range(0, len(body), 65536):
                        self.wfile.write(body[i:i + 65536])
                        self.wfile.flush()
                        time.sleep(0.08)
                except (BrokenPipeError, ConnectionResetError):
                    log.write("cancelled\n")
                return
            name = "tampered.tar.gz" if first and mode == "tamper" else "Cortex.app.tar.gz"
            return self.send(open(os.path.join(www, name), "rb").read(), "application/octet-stream")
        self.send_response(404)
        self.end_headers()
s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
open(os.path.join(W, "port"), "w").write(str(s.server_address[1]))
s.serve_forever()
PY
# One run: the loopback server in <mode> (none for the launch runs), then the app. Prints the app's final line
# in $line. T35: <stage> is the run's CORTEX_UPDATE_DIR.
run() {
local mode=$1 stage=$2
fresh_data
rm -f $W/port $W/requests.log
SERVER=""
if [[ $mode == launch* ]]; then
  # No server: the check fails quietly; the kept update is handled before the window opens.
  PORT=1
else
/usr/bin/python3 -I $W/server.py $W $mode &
SERVER=$!
for i in {1..100}; do [[ -s $W/port ]] && break; sleep 0.05; done
PORT=$(cat $W/port 2>/dev/null)
[[ -n $PORT ]] || { echo "  FAILED: the loopback server did not start"; kill $SERVER 2>/dev/null; fail=1; return }
fi
/usr/bin/python3 -I - $W/key.pub $W/updater.json $PORT <<'PY'
import json, sys
pub = open(sys.argv[1]).read().strip()
json.dump({"pubkey": pub, "endpoints": [f"http://127.0.0.1:{sys.argv[3]}/latest.json"],
           "dangerousInsecureTransportProtocol": True}, open(sys.argv[2], "w"))
PY
local variant=""
[[ $mode == tamper ]] || variant=$mode
local t0=$(ms)
out=$(env -u CORTEX_WRITE_REAL_DATA -u CLAUDE_CONFIG_DIR -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy -u ALL_PROXY \
  HOME=$H SHELL=/bin/sh PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 NO_PROXY=127.0.0.1 no_proxy=127.0.0.1 \
  CORTEX_DATA_DIR=$D CORTEX_AGENTS_PATH=/usr/bin:/bin CORTEX_CLAUDE_BIN=/usr/bin/false \
  CORTEX_UPDATER_CONFIG=$W/updater.json CORTEX_SMOKE_UPDATE_SHA256=$([[ $mode == cancel ]] && echo $SLOW_SHA || echo $SHA) \
  CORTEX_SMOKE_UPDATE_VARIANT=$variant CORTEX_UPDATE_DIR=$stage \
  CORTEX_SMOKE=updates $BIN 2>$ERR)
code=$?
local t1=$(ms)
[[ -n $SERVER ]] && { kill $SERVER 2>/dev/null; wait $SERVER 2>/dev/null }
line=$(print -r -- "$out" | grep '^{"smoke"')
echo "updates ($mode): $line"
grep '^updates:' $ERR
echo "updates ($mode): exit $code in $(( t1 - t0 )) ms"
[[ $code == 0 ]] || { echo "  FAILED: code $code (stderr in $ERR)"; fail=1 }
manifests=$(cat $W/requests.log 2>/dev/null | grep -c '^/latest.json$')
artifacts=$(cat $W/requests.log 2>/dev/null | grep -c '^/Cortex.app.tar.gz$')
echo "updates ($mode): server requests: latest.json $manifests, artifact $artifacts"
if [[ $mode != launch* ]]; then
  (( manifests >= 1 )) || { echo "  FAILED: no check reached the server"; fail=1 }
  [[ $artifacts == 2 ]] || { echo "  FAILED: 2 artifact downloads expected (one per click)"; fail=1 }
fi
# T35: the kept update is never in the data folder.
[[ -n $(find $D -name 'update.bin*' -o -name 'update.json*' 2>/dev/null) ]] && { echo "  FAILED: an update file in the data folder"; fail=1 }
# Nothing about the key in what the app printed.
grep -q 'untrusted comment' $ERR && { echo "  FAILED: key material in the app's stderr"; fail=1 }
[[ -e $D/.instance.lock ]] && { echo "  FAILED: .instance.lock not removed"; fail=1 }
}

ms() { perl -MTime::HiRes=time -e 'printf "%.0f", time*1000' }
S=$W/stage
rm -rf $S(N) $S-*(N)
run tamper $S
[[ $line == '{"smoke":"ok","found":"0.1.1","downloadedWithoutClick":false,"tamperedRefused":true,"keptOutsideData":true,"state":"later","dataChanged":false}' ]] || { echo "  FAILED: unexpected line"; fail=1 }
[[ -f $S/update.bin && -f $S/update.json ]] || { echo "  FAILED: the verified update was not kept in $S"; fail=1 }
cmp -s $S/update.bin $W/www/Cortex.app.tar.gz || { echo "  FAILED: the kept bytes are not the intact artifact"; fail=1 }
cp -R $S $W/kept
for v in wrong-key version-mismatch; do
  rm -rf $S-$v
  run $v $S-$v
  [[ $line == "{\"smoke\":\"ok\",\"variant\":\"$v\",\"found\":\"0.1.1\",\"refusedTwice\":true,\"kept\":false,\"recorded\":0,\"dataChanged\":false}" ]] || { echo "  FAILED: unexpected line ($v)"; fail=1 }
done
rm -rf $S-cancel
run cancel $S-cancel
[[ $line == '{"smoke":"ok","variant":"cancel","found":"0.1.1","cancelled":true,"state":"recorded","recorded":1,"kept":false,"dataChanged":false}' ]] || { echo "  FAILED: unexpected line (cancel)"; fail=1 }
grep -qx cancelled $W/requests.log 2>/dev/null || echo "updates (cancel): the server did not see the connection drop (the download may have been buffered)"
# The launches, each on a copy of what the default run kept.
# T35c: launch-older (0.0.9, strictly older than the app's 0.1.0: review N6); launch-other-bundle (kept by another copy
# of Cortex: left alone, review M1).
for v in launch launch-tampered launch-old launch-older launch-other-bundle; do
  rm -rf $S-$v && cp -R $W/kept $S-$v
  case $v in
    launch-tampered) /usr/bin/python3 -I - $S-$v <<'PY'
import hashlib, json, os, sys
d = sys.argv[1]
b = bytearray(open(os.path.join(d, "update.bin"), "rb").read()); b[len(b) // 3] ^= 0x01
open(os.path.join(d, "update.bin"), "wb").write(bytes(b))
j = json.load(open(os.path.join(d, "update.json"))); j["sha256"] = hashlib.sha256(bytes(b)).hexdigest()
json.dump(j, open(os.path.join(d, "update.json"), "w"))
PY
    ;;
    launch-old) /usr/bin/python3 -I - $S-$v <<'PY'
import json, os, sys
p = os.path.join(sys.argv[1], "update.json")
j = json.load(open(p)); j["version"] = "0.1.0"; j["manifest"]["version"] = "0.1.0"
json.dump(j, open(p, "w"))
PY
    ;;
    launch-older) /usr/bin/python3 -I - $S-$v <<'PY'
import json, os, sys
p = os.path.join(sys.argv[1], "update.json")
j = json.load(open(p)); j["version"] = "0.0.9"; j["manifest"]["version"] = "0.0.9"
json.dump(j, open(p, "w"))
PY
    ;;
    launch-other-bundle) /usr/bin/python3 -I - $S-$v <<'PY'
import json, os, sys
p = os.path.join(sys.argv[1], "update.json")
j = json.load(open(p)); assert j.get("bundle") is None, j.get("bundle"); j["bundle"] = "/Applications/Elsewhere/Cortex Tauri.app"
json.dump(j, open(p, "w"))
PY
    ;;
  esac
  run $v $S-$v
  want=0; [[ $v == launch ]] && want=1
  kept=false; [[ $v == launch-other-bundle ]] && kept=true
  [[ $line == "{\"smoke\":\"ok\",\"variant\":\"$v\",\"recorded\":$want,\"kept\":$kept,\"dataChanged\":false}" ]] || { echo "  FAILED: unexpected line ($v)"; fail=1 }
  if [[ $kept == true ]]; then
    cmp -s $S-$v/update.bin $W/kept/update.bin || { echo "  FAILED: $v touched another copy's kept update"; fail=1 }
  else
    [[ -e $S-$v/update.bin || -e $S-$v/update.json ]] && { echo "  FAILED: $v left the kept update"; fail=1 }
  fi
done
exit $fail
