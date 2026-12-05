# T6: mappa del sistema agentico

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`. Riferimento: piano §5.4, prototipo commit `987785f`.*

## Obiettivo

La scheda **Agenti** di un progetto (e di una cartella bot) mostra il sistema agentico **scoperto davvero** nella cartella: istruzioni, agenti, comandi, skill, hook, server MCP, plugin e marketplace, pipeline (T7), più **In esecuzione ora**.

## Fuori scope

Installare plugin dalla rete senza conferma; avviare server MCP per testarli in automatico (solo su richiesta, con conferma).

## Rust

`agentic/scan.rs`, sola lettura, nessuna rete, limiti di profondità e dimensione:

- Istruzioni: `CLAUDE.md` (anche annidati), `AGENTS.md`, `.cursor/rules/**`, `QWEN.md`/`GEMINI.md` se presenti.
- Agenti: `.claude/agents/*.md` (frontmatter: nome, descrizione, modello, strumenti), equivalenti Codex/Qwen se documentati (altrimenti «da verificare»).
- Comandi: `.claude/commands/**`. Skill: `.claude/skills/**/SKILL.md`, skill dei plugin.
- Hook: `.claude/settings.json` (+ `settings.local.json`) → `hooks`.
- Server MCP: `.mcp.json` (nome, comando, stato «non provato»; prova di connessione solo su richiesta).
- Plugin e marketplace: `.claude-plugin/marketplace.json` nel repo, plugin installati a livello progetto. I file a livello utente (`~/.claude/…`) **non** si leggono in v1 (*default, modificabile*: servirebbe il consenso esplicito di Francesco).
- Memorie degli agenti: file di memoria nel repo dichiarati dagli agenti (nessuna lettura di `~/.claude/projects`).

Comandi: `scan_agentic(projectId) -> AgenticMap`, `read_agent(projectId, path) -> AgentDetail`, `write_agent(projectId, path, text, expectedHash)` (con conferma), `list_marketplaces(projectId)`, `plugin_action(projectId, pluginId, action)` (solo con conferma, solo file del progetto). Evento `agentic-changed` dal watcher di T4.

## Frontend

Mappa a schede con conteggi, percorsi, badge piattaforma; stato vuoto «Nessun sistema agentico trovato» con suggerimento. Dettaglio agente: Configurazione (frontmatter + file grezzo modificabile), Memorie (ricerca), Provenienza, Usato da (chat, bot, pipeline che lo citano), Giri recenti (dal registro «in esecuzione» di T3). Marketplace: installati/disponibili, Installa/Aggiorna/Rimuovi con conferma. In cima, **In esecuzione ora**.

## Criteri di accettazione

1. Fixture `/tmp` con tre progetti: ricco, minimale, vuoto → conteggi e percorsi attesi; frontmatter malformato → avviso, non crash.
2. Nessun accesso fuori dalla cartella del progetto (test che fallisce se lo scanner apre percorsi esterni, symlink compresi).
3. Modifica di un agente con conflitto → banner, nessuna sovrascrittura.
4. Scansione di un repo fixture grande (5.000 file) < 300 ms fuori dal thread UI.

## Rischi

Formati di Codex/Qwen/Cursor che cambiano: lettori tolleranti, «da verificare» esplicito. Privacy: niente file utente globali senza consenso.
