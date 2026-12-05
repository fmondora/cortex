# T2: terminale e Sessioni

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`.*

## Obiettivo

Terminale vero (shell di login e agenti) come **scheda accanto alla chat** (Chat · Terminale, *default, modificabile*) e **Sessioni** (worktree + agente + log + diff + Approva/Scarta), con gli stessi file dell'app Swift.

## Fuori scope

Attenzioni persistenti da campanella/silenzio (qui si emette solo l'evento; la lista arriva in T3). Bot che lanciano Sessioni (T5). Libgit2.

## Fonti da portare

`TerminalSession.swift`, `TerminalStore.swift`, `TerminalCommandBuilder.swift`, `TerminalActivity.swift`, `AgentProvider.swift`, `AgentDetector.swift`, `AgentProcess.swift`, `ProcessGroup.swift`, `WorktreeSession.swift`, `WorktreeService.swift`, `Git.swift`, `SessionStore.swift`; test `TerminalCommandBuilderTests`, `TerminalStoreTests`, `WorktreeSessionTests`, `AgentProviderTests`, `AgentSessionTests`, `ByteRoundTripTests`. Renderer di Claude a schermo intero: spec bot §12.

## Dati

`terminals/<projectID>.json` (senza scrollback), `terminal-settings.json`, `agents.json`, `sessions.json`, `logs/<sessionID>.log`: formati Swift.

## Rust

- `pty/`: modulo nostro su `portable-pty` (non un plugin come unica dipendenza). Spawn in gruppo di processi, `TERM=xterm-256color`, `TERM_PROGRAM=Cortex`, dimensioni iniziali **prima** dell'avvio del programma, resize, UTF-8 senza tagli a metà carattere, chiusura gentile (SIGHUP → SIGTERM → SIGKILL).
- Byte del PTY verso la UI su **Channel** (accorpati ~8 ms), input dalla UI via `invoke`.
- `agents/`: registro (`agents.json`), rilevamento PATH della shell di login, rifiuto dei flag pericolosi come Swift.
- `sessions/`: `git worktree add` su branch `cortex/<slug>`, agente nella worktree, log su Channel e su file, `git diff` strutturato, Approva = `merge --no-ff` nel branch di partenza, Scarta = rimozione worktree e branch, con gli stessi controlli di Swift (repo sporco, conflitti).
- Lock: un terminale con un agente in modifica e una Sessione prendono il `WorkspaceEditLock` (proprietari `terminale <id>`, `sessione <id>`).

Comandi: `open_terminal(projectId, program, workspace, onData: Channel<Bytes>) -> TerminalId`, `write_terminal(id, data)`, `resize_terminal(id, cols, rows)`, `close_terminal(id)`, `reopen_terminal(id)` (agente con `--resume`), `list_terminals(projectId)`, `start_session(projectId, prompt, agentId, onLog: Channel) -> Session`, `list_sessions(projectId)`, `session_diff(sessionId) -> Diff`, `approve_session`, `discard_session`, `list_agents`, `detect_agents`. Eventi: `terminal-activity { id, kind: bell | silence8s | exited }`, `sessions-changed`, `lock-changed`.

## Frontend

- Scheda **Terminale** accanto a Chat nel riquadro; più terminali per progetto (elenco in barra 2 › Agenti). xterm.js 6, addon WebGL se regge, **fallback automatico al DOM** al primo errore o con l'interruttore in Impostazioni › Terminale. Niente trasparenza.
- **⇧Invio = ESC+CR**. Riapri con `--resume`. Copia/incolla, ricerca, dimensione font dal tema.
- Barra 2 › **Agenti**: In esecuzione, **Sessioni** (stato, branch), terminali aperti.
- Riquadro **Sessione**: passi/log, **diff** a blocchi per file, **Approva** e **Scarta** chiari (conferma su Scarta).
- Chat (T1): lo spazio di lavoro può ora essere una Sessione creata qui; l'avviso «unita/scartata» diventa reale.

## Criteri di accettazione

1. `cargo test`: costruzione dei comandi come `TerminalCommandBuilder` (casi dei test Swift), PTY con `/bin/sh` in `/tmp` (eco, resize, UTF-8 a 4 byte spezzato tra due letture, chiusura che non lascia figli), ciclo di vita, ⇧Invio → `\x1b\r`.
2. `cargo test` su git in un repo fixture `/tmp`: crea Sessione, l'agente finto modifica un file, diff atteso, Approva unisce con merge `--no-ff`, Scarta rimuove worktree e branch; repo sporco e conflitto producono errori leggibili.
3. File `terminals/`, `sessions.json`, `agents.json` scritti da Tauri si leggono con i decoder portati da Swift e viceversa (fixture).
4. vitest: fallback WebGL → DOM simulato; ⇧Invio; elenco Sessioni e pulsanti.
5. Smoke `CORTEX_SMOKE=terminal`: apre `/bin/sh` nel progetto fixture, scrive `echo cortex-ok`, legge l'output dal Channel, chiude; `CORTEX_SMOKE=session` con agente finto: crea, diffa, approva in un repo fixture.
6. Verifica a mano (se il Mac è libero, sola finestra): WebGL o DOM, nessun ghosting evidente con l'output di un agente finto.

## Rischi

WebGL in WKWebView (xterm #5847); PTY e gruppi di processi; renderer di Claude a schermo intero (dimensioni all'avvio); merge con hook del repo.
