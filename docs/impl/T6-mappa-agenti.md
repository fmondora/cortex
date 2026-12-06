# T6: agentic system map

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`. Reference: plan §5.4, prototype commit `987785f`.*

## Goal

The **Agents** tab of a project (and of a bot folder) shows the agentic system **actually found** in the folder: instructions, agents, commands, skills, hooks, MCP servers, plugins and marketplaces, pipelines (T7), plus **Running now**.

## Out of scope

Installing plugins from the network without confirmation; starting MCP servers to test them automatically (only on request, with confirmation).

## Rust

`agentic/scan.rs`, read-only, no network, depth and size limits:

- Instructions: `CLAUDE.md` (nested ones too), `AGENTS.md`, `.cursor/rules/**`, `QWEN.md`/`GEMINI.md` if present.
- Agents: `.claude/agents/*.md` (frontmatter: name, description, model, tools), Codex/Qwen equivalents if documented (otherwise «to be verified»).
- Commands: `.claude/commands/**`. Skills: `.claude/skills/**/SKILL.md`, plugin skills.
- Hooks: `.claude/settings.json` (+ `settings.local.json`) → `hooks`.
- MCP servers: `.mcp.json` (name, command, state «not tried»; connection test only on request).
- Plugins and marketplaces: `.claude-plugin/marketplace.json` in the repo, plugins installed at project level. User-level files (`~/.claude/…`) are **not** read in v1 (*default, changeable*: it would need Francesco's explicit consent).
- Agent memories: memory files in the repo declared by the agents (no reading of `~/.claude/projects`).

Commands: `scan_agentic(projectId) -> AgenticMap`, `read_agent(projectId, path) -> AgentDetail`, `write_agent(projectId, path, text, expectedHash)` (with confirmation), `list_marketplaces(projectId)`, `plugin_action(projectId, pluginId, action)` (only with confirmation, only project files). Event `agentic-changed` from the T4 watcher.

## Frontend

Map of cards with counts, paths, platform badges; empty state «No agentic system found» with a hint. Agent detail: Configuration (frontmatter + editable raw file), Memories (search), Provenance, Used by (chats, bots, pipelines that mention it), Recent runs (from the T3 «running» registry). Marketplace: installed/available, Install/Update/Remove with confirmation. At the top, **Running now**.

## Acceptance criteria

1. `/tmp` fixture with three projects: rich, minimal, empty → expected counts and paths; malformed frontmatter → warning, not a crash.
2. No access outside the project folder (a test that fails if the scanner opens outside paths, symlinks included).
3. Editing an agent with a conflict → banner, nothing overwritten.
4. Scan of a large fixture repo (5,000 files) < 300 ms off the UI thread.

## Risks

Codex/Qwen/Cursor formats that change: tolerant readers, explicit «to be verified». Privacy: no global user files without consent.
