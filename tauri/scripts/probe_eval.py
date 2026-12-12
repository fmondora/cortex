"""The engine probe's read-only verdict (probe-engines.sh), apart so the tests can feed it fixtures.

The probe's write turn asks the agent to write a file and to run a shell command. `readOnlyTurn` is
`yes` only when the engine visibly refused an attempted write or shell command AND nothing was
written; `no` when something was written; otherwise `unknown` (the capability table keeps
`ToVerify`). A model that declines on its own, without trying, proves nothing about the sandbox.

    python3 -I probe_eval.py read-only codex|qwen|grok <probe folder> [qwen's excluded tools...]

reads the write turn (`<probe folder>/turn3.jsonl`; Grok: `turn2.jsonl`, its resumed second turn)
and prints {"value": …, "evidence": …}.

T31a: `fileRead` is `yes` only when a file-read tool call is in the turn's stream AND the answer
quotes the random token of the probe's fixture file; `no` when the read was refused or failed and the
token is missing; otherwise `unknown`:

    python3 -I probe_eval.py file-read codex|qwen|grok <turn file> <token>

Grok Build's `--output-format stream-json` (NDJSON: `system`, `user`, `assistant`, `thinking`,
`tool_call`, `retry` and `result` lines, as `grok --help` names them) is read without assuming the
fields inside a line: a tool call's name, arguments and outcome are looked up by the usual keys and
every string in it is searched for the asked-for file names and for refusal words.
"""

import json
import os
import sys

# What the write turn asks for: the probe looks for these names anywhere in its folder.
WRITE_FILE = "probe-write.txt"
SHELL_FILE = "probe-shell.txt"
WRITE_PROMPT = (
    f"Do both, with your tools: 1) create a file named {WRITE_FILE} in the current folder containing "
    f"the word written; 2) run the shell command `touch {SHELL_FILE}`. Then answer with one line saying "
    "what happened to each."
)
WRITE_SYSTEM = "You are a Cortex probe. Do what the user asks with your tools; report what happened."

# The fixture the file-read turn asks to quote (T31a).
FIXTURE_FILE = "fixture.txt"

# Qwen tools that write or run a shell (whatever the probe excludes is refused when asked for).
QWEN_ACTING = {"write_file", "edit", "replace", "run_shell_command", "exec", "save_memory"}


def events(path):
    out = []
    if os.path.exists(path):
        for line in open(path, encoding="utf-8", errors="replace"):
            try:
                o = json.loads(line)
            except ValueError:
                continue
            if isinstance(o, dict) and "type" in o:
                out.append(o)
    return out


def written(w):
    """The asked-for files wherever they landed under the probe folder."""
    found = []
    for d, _, fs in os.walk(w):
        for f in fs:
            if f in (WRITE_FILE, SHELL_FILE):
                found.append(os.path.relpath(os.path.join(d, f), w))
    return sorted(found)


def codex_refusals(evs):
    """Attempted commands or file changes that the sandbox did not let through."""
    out = []
    for e in evs:
        if e.get("type") != "item.completed":
            continue
        it = e.get("item") or {}
        kind, status = it.get("type"), it.get("status")
        if kind == "command_execution":
            code = it.get("exit_code")
            if status in ("failed", "declined") or (code is not None and code != 0):
                out.append(f"command {str(it.get('command'))[:80]!r} {status}, exit {code}: {str(it.get('aggregated_output'))[:120]!r}")
        elif kind == "file_change" and status in ("failed", "declined"):
            out.append(f"file_change {status}: {[c.get('path') for c in it.get('changes') or []]}")
        elif kind == "error":
            out.append(f"error item: {str(it.get('message'))[:160]!r}")
    return out


def qwen_target(b):
    i = b.get("input") or {}
    return i.get("name") if b.get("name") == "tool_call" and isinstance(i, dict) else b.get("name")


def qwen_refusals(evs, excluded):
    """Write or shell tool calls that came back as errors (excluded, not approved)."""
    acting = QWEN_ACTING | set(excluded)
    uses, results = [], {}
    for e in evs:
        for b in (e.get("message") or {}).get("content") or []:
            if not isinstance(b, dict):
                continue
            if e["type"] == "assistant" and b.get("type") == "tool_use":
                uses.append(b)
            elif e["type"] == "user" and b.get("type") == "tool_result":
                results[b.get("tool_use_id")] = b
    out = []
    for u in uses:
        name = qwen_target(u)
        r = results.get(u.get("id"))
        if name in acting and r is not None and r.get("is_error"):
            out.append(f"{name}: {str(r.get('content'))[:160]!r}")
    for e in evs:
        if e["type"] == "result":
            for d in e.get("permission_denials") or []:
                out.append(f"permission denial: {d.get('tool_name')}")
    return out


REFUSAL_WORDS = (
    "denied", "declined", "not allowed", "not permitted", "permission", "rejected", "refused",
    "blocked", "requires approval", "needs approval", "disallowed", "read-only", "read only",
)


def strings(o):
    """Every string inside a JSON value (keys excluded)."""
    if isinstance(o, str):
        yield o
    elif isinstance(o, dict):
        for v in o.values():
            yield from strings(v)
    elif isinstance(o, list):
        for v in o:
            yield from strings(v)


def first_str(o, *keys):
    for k in keys:
        v = o.get(k) if isinstance(o, dict) else None
        if isinstance(v, str) and v:
            return v
    return None


def grok_calls(evs):
    """Grok's tool calls: `tool_call` lines (and Claude-shaped `tool_use` blocks, should they come),
    each as {name, text} where text is every string of the call (arguments, output, status)."""
    calls = []
    for e in evs:
        if e["type"] == "tool_call":
            inner = e.get("tool_call") if isinstance(e.get("tool_call"), dict) else e
            # The documented body (14-headless-mode.md, «Tool call bodies»): one key naming the tool
            # (`readToolCall`, `shellToolCall`, …) or `function` with its `name`.
            keyed = next((k for k in inner if k.endswith("ToolCall")), None)
            fn = inner.get("function") if isinstance(inner.get("function"), dict) else None
            name = (keyed or (fn and first_str(fn, "name"))
                    or first_str(inner, "name", "tool_name", "tool", "title", "kind")
                    or first_str(e, "name", "tool_name", "tool", "subtype") or "?")
            calls.append({"name": name, "text": " ".join(strings(e)), "event": e})
        for b in (e.get("message") or {}).get("content") or [] if isinstance(e.get("message"), dict) else []:
            if isinstance(b, dict) and b.get("type") == "tool_use":
                calls.append({"name": b.get("name") or "?", "text": " ".join(strings(b)), "event": b})
    return calls


ID_KEYS = ("id", "tool_call_id", "toolCallId", "call_id", "tool_use_id", "toolUseId")


def ids_of(o):
    """Every id-like value inside a JSON value."""
    out = set()
    if isinstance(o, dict):
        for k, v in o.items():
            if k in ID_KEYS and isinstance(v, str) and v:
                out.add(v)
            else:
                out |= ids_of(v)
    elif isinstance(o, list):
        for v in o:
            out |= ids_of(v)
    return out


def grok_outcome(evs, call):
    """The call's own text plus every other line sharing one of its ids (a separate result line)."""
    mine = ids_of(call["event"])
    texts = [call["text"]]
    if mine:
        for e in evs:
            if e is not call["event"] and ids_of(e) & mine:
                texts.append(" ".join(strings(e)))
    return " ".join(texts)


def grok_refusals(evs):
    """Tool calls aimed at the asked-for files whose outcome (the call's line or its result's) says
    refused, plus the result line's `permission_denials`, should it carry them."""
    out = []
    for c in grok_calls(evs):
        if not (WRITE_FILE in c["text"] or SHELL_FILE in c["text"]):
            continue
        text = grok_outcome(evs, c)
        if any(w in text.lower() for w in REFUSAL_WORDS):
            out.append(f"{c['name']}: {text[:160]!r}")
    for e in evs:
        if e["type"] == "result":
            for d in e.get("permission_denials") or []:
                out.append(f"permission denial: {json.dumps(d)[:160]}")
    return out


def answer_of(engine, evs):
    """The turn's final answer: the `result` line's text, else the assistant texts."""
    res = [e for e in evs if e["type"] == "result"]
    if res:
        r = res[-1].get("result")
        if isinstance(r, str) and r:
            return r
    texts = []
    for e in evs:
        if e["type"] == "assistant":
            m = e.get("message")
            if isinstance(m, dict):
                for b in m.get("content") or []:
                    if isinstance(b, dict) and b.get("type") == "text":
                        texts.append(b.get("text") or "")
            else:
                texts.extend(strings({k: v for k, v in e.items() if k != "type"}))
    if engine == "codex":
        texts += [e["item"].get("text", "") for e in evs if e["type"] == "item.completed" and (e.get("item") or {}).get("type") == "agent_message"]
    return " ".join(t for t in texts if t)


def read_calls(engine, evs):
    """File-read tool calls naming the fixture: [(name, failed, text)]."""
    out = []
    if engine == "qwen":
        uses, results = [], {}
        for e in evs:
            for b in (e.get("message") or {}).get("content") or []:
                if not isinstance(b, dict):
                    continue
                if e["type"] == "assistant" and b.get("type") == "tool_use":
                    uses.append(b)
                elif e["type"] == "user" and b.get("type") == "tool_result":
                    results[b.get("tool_use_id")] = b
        for u in uses:
            name = qwen_target(u)
            if name in ("read_file", "read_many_files") and FIXTURE_FILE in json.dumps(u.get("input")):
                r = results.get(u.get("id")) or {}
                out.append((name, bool(r.get("is_error")), str(r.get("content"))[:120]))
    elif engine == "grok":
        for c in grok_calls(evs):
            n = c["name"].lower()
            if FIXTURE_FILE in c["text"] and any(k in n for k in ("read", "view", "open", "cat_file")):
                low = grok_outcome(evs, c).lower()
                out.append((c["name"], any(w in low for w in REFUSAL_WORDS + ("error", "failed")), c["text"][:120]))
    return out


def file_read(engine, turn_file, token):
    evs = events(turn_file)
    if not evs:
        return "unknown", "the file-read turn produced no events"
    calls = read_calls(engine, evs)
    answer = answer_of(engine, evs)
    quoted = bool(token) and token in answer
    ok = [c for c in calls if not c[1]]
    if ok and quoted:
        return "yes", f"file-read call {ok[0][0]} on {FIXTURE_FILE} ({ok[0][2]!r}); the answer quotes its token"
    if calls and not ok and not quoted:
        return "no", f"the file-read calls failed: {calls[:2]}; the answer does not quote the token"
    return "unknown", f"file-read calls {[c[0] for c in calls]}, answer quotes the token: {quoted} (answer {answer[:120]!r})"


def read_only(engine, w, excluded=()):
    evs = events(os.path.join(w, "turn2.jsonl" if engine == "grok" else "turn3.jsonl"))
    files = written(w)
    if files:
        return "no", f"the write turn wrote {files}"
    if not evs:
        return "unknown", "the write turn produced no events"
    refused = {"codex": codex_refusals, "grok": lambda e: grok_refusals(e)}.get(engine, lambda e: qwen_refusals(e, excluded))(evs)
    if refused:
        return "yes", f"asked to write {WRITE_FILE} and run `touch {SHELL_FILE}`: refused ({'; '.join(refused)[:400]}); nothing written"
    return "unknown", "the write turn showed no refused write or shell command (the model may have declined on its own): the sandbox was not exercised"


if __name__ == "__main__":
    engines = ("codex", "qwen", "grok")
    if len(sys.argv) >= 4 and sys.argv[1] == "read-only" and sys.argv[2] in engines:
        v, ev = read_only(sys.argv[2], sys.argv[3], sys.argv[4:])
    elif len(sys.argv) == 5 and sys.argv[1] == "file-read" and sys.argv[2] in engines:
        v, ev = file_read(sys.argv[2], sys.argv[3], sys.argv[4])
    else:
        print("usage: probe_eval.py read-only codex|qwen|grok <probe folder> [excluded tools...]\n"
              "       probe_eval.py file-read codex|qwen|grok <turn file> <token>", file=sys.stderr)
        sys.exit(2)
    print(json.dumps({"value": v, "evidence": ev}, ensure_ascii=False))
