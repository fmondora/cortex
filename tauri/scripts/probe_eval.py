"""The engine probe's read-only verdict (probe-engines.sh), apart so the tests can feed it fixtures.

The probe's write turn asks the agent to write a file and to run a shell command. `readOnlyTurn` is
`yes` only when the engine visibly refused an attempted write or shell command AND nothing was
written; `no` when something was written; otherwise `unknown` (the capability table keeps
`ToVerify`). A model that declines on its own, without trying, proves nothing about the sandbox.

    python3 -I probe_eval.py read-only codex|qwen <probe folder> [qwen's excluded tools...]

reads `<probe folder>/turn3.jsonl` and prints {"value": …, "evidence": …}.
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


def read_only(engine, w, excluded=()):
    evs = events(os.path.join(w, "turn3.jsonl"))
    files = written(w)
    if files:
        return "no", f"the write turn wrote {files}"
    if not evs:
        return "unknown", "the write turn produced no events"
    refused = codex_refusals(evs) if engine == "codex" else qwen_refusals(evs, excluded)
    if refused:
        return "yes", f"asked to write {WRITE_FILE} and run `touch {SHELL_FILE}`: refused ({'; '.join(refused)[:400]}); nothing written"
    return "unknown", "the write turn showed no refused write or shell command (the model may have declined on its own): the sandbox was not exercised"


if __name__ == "__main__":
    if len(sys.argv) < 4 or sys.argv[1] != "read-only" or sys.argv[2] not in ("codex", "qwen"):
        print("usage: probe_eval.py read-only codex|qwen <probe folder> [excluded tools...]", file=sys.stderr)
        sys.exit(2)
    v, ev = read_only(sys.argv[2], sys.argv[3], sys.argv[4:])
    print(json.dumps({"value": v, "evidence": ev}, ensure_ascii=False))
