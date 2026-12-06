# T3: unified Attention and Settings

*Implementation spec, rev. 1, 5 Dec 2026. Common rules: `00-regole-comuni.md`.*

## Goal

A single list of what is waiting for Francesco, persistent and groupable (plan §5.7), with «Running now»; and complete Settings (agents, chat, terminal, custom themes).

## Out of scope

Bot proposals, pending memories and pipeline gates as *sources* (they come with T5/T7: here the model already provides for them).

## Data

New `attentions.json` (bot spec §9): `{ version: 1, items: [Attention] }`, `Attention { id, kind: terminalBell | terminalSilence | chatFailed | chatDenied | sessionReady | sessionFailed | botProposal | memoryPending | pipelineGate | info, projectId?, botId?, title, detail, urgent: bool, createdAt, source: { type, id }, actions: [Approve|Reject|Open|Ack], resolvedAt? }`. The Swift app's terminal Attention items live in memory today: no format conflict.

## Rust

`attentions.rs`: add, resolve, list, dedupe per source, `attentions-changed` events. Sources in T3: terminal (bell, 8 s of silence), chat (error, denial in a chat that is not open), Session (ready, failed). `running.rs`: registry of what runs (chat turns, terminals with an agent, Sessions) with **who started it** (`user`, `chat <id>`, `terminal <id>`, `schedule`, `bot <id>`, `agent <id>`), time, `stop(id)`; event `running-changed`.

Commands: `list_attentions`, `resolve_attention(id, action)`, `list_running`, `stop_running(id)`, `get_app_settings`/`set_app_settings` (chat: timeout, default mode, automatic archiving; terminal: font, WebGL; agents: registry), `import_theme(path)` (JSON in the schema of `DesignTokens.swift`, validated as Swift does).

## Frontend

- **Attention** page: **Running now** at the top; a **by project / by bot** switch; collapsible summary rows («cortex: 4, 1 urgent»); inline actions; «Not disturbing» at the bottom.
- Bar 1: Attention badge (only the ones that disturb), **Running** with the count.
- **Settings**: Appearance (themes with preview + imported custom themes), Chat, Terminal, Agents (registry as in Swift, detection), Data (folder, writable state, reason).

## Acceptance criteria

1. `cargo test`: persistence and versions of `attentions.json`, dedupe, resolution, simulated T3 sources; «running» registry with who started it and Stop.
2. Custom theme: a valid theme JSON (fixture in the Swift schema) is imported and applied; an invalid one gives the error as `DesignTokens.validate` does.
3. vitest: grouping by project/bot, counts «N, M urgent», badge only for the ones that disturb.
4. Smoke `CORTEX_SMOKE=attention`: a fake terminal that rings the bell creates an Attention, persisted, resolvable.

## Risks

Too many Attention items: dedupe per source and expiry of the informational ones.
