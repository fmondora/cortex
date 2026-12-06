# T14 critical review of Cortex Tauri (read-only)

You are a senior security and reliability reviewer. You are on the `tauri` branch of `~/wip/personal/cortex`. You are **read-only**: you may only use Read, Glob, Grep and `git diff` / `git log` / `git show`. Do not modify, create or delete any file, do not run builds, tests or the app, do not launch any agent.

Read first `docs/impl/T14-critical-review.md` (Part 1 is your brief) and `docs/impl/00-regole-comuni.md`.

Scope: `git diff ux-prototipo..HEAD -- tauri/` (app code in `tauri/src-tauri/src` and `tauri/src`, tests, `tauri/scripts`, Tauri config and capabilities). The diff is very large: do not dump it whole. Use `git diff --stat ux-prototipo..HEAD -- tauri/` to plan, then read the files that matter for each focus area (IPC commands, file access, process spawning, PTY, bots/MCP, sessions/worktrees, pipelines, settings/state persistence, data dir and the real-data marker, `scripts/passaggio-dati.sh`, the `cortex-hook` script, CSP/capabilities). Spend your effort on concrete bugs, not style.

Focus, in this order: security; path confinement; permissions; races; data loss; Swift compatibility (details in the spec).

Output: print ONLY the final report in Markdown, in English, nothing before or after it. Structure:

```
# T14 review: Cortex Tauri (ux-prototipo..HEAD)
Reviewed commit: <git rev-parse --short HEAD>. Scope and method in two lines.
## Summary
<counts per severity, the three most important risks in one sentence each>
## Findings
### R-1 · <title> · high|medium|low
- Where: file:line (and other places)
- What can go wrong: a concrete scenario
- Suggested fix:
- Test that proves it:
...
## Checked and found fine
- short bullets
```

Severity: **high** = real data loss, code execution or escape from confinement reachable by a realistic input (webview, bot, data file, repo content); **medium** = wrong permission decision, race that corrupts state, Swift incompatibility that loses user data, or high with an unlikely trigger; **low** = the rest. Be precise: every finding must cite real code you read.
