# T3: Attenzioni unificate e Impostazioni

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`.*

## Obiettivo

Una sola lista di ciò che aspetta Francesco, persistente e raggruppabile (piano §5.7), con «In esecuzione ora»; e le Impostazioni complete (agenti, chat, terminale, temi personalizzati).

## Fuori scope

Proposte dei bot, memorie in attesa e cancelli delle pipeline come *sorgenti* (arrivano con T5/T7: qui il modello le prevede già).

## Dati

Nuovo `attentions.json` (spec bot §9): `{ version: 1, items: [Attention] }`, `Attention { id, kind: terminalBell | terminalSilence | chatFailed | chatDenied | sessionReady | sessionFailed | botProposal | memoryPending | pipelineGate | info, projectId?, botId?, title, detail, urgent: bool, createdAt, source: { type, id }, actions: [Approve|Reject|Open|Ack], resolvedAt? }`. Le Attenzioni dei terminali dell'app Swift oggi sono in memoria: nessun conflitto di formato.

## Rust

`attentions.rs`: aggiungi, risolvi, elenco, deduplica per sorgente, eventi `attentions-changed`. Sorgenti in T3: terminale (campanella, 8 s di silenzio), chat (errore, rifiuto in una chat non aperta), Sessione (pronta, fallita). `running.rs`: registro di ciò che gira (turni chat, terminali con agente, Sessioni) con **chi l'ha avviato** (`user`, `chat <id>`, `terminal <id>`, `schedule`, `bot <id>`, `agent <id>`), tempo, `stop(id)`; evento `running-changed`.

Comandi: `list_attentions`, `resolve_attention(id, action)`, `list_running`, `stop_running(id)`, `get_app_settings`/`set_app_settings` (chat: timeout, modalità di default, archiviazione automatica; terminale: font, WebGL; agenti: registro), `import_theme(path)` (JSON nello schema di `DesignTokens.swift`, validato come Swift).

## Frontend

- Pagina **Attenzioni**: in cima **In esecuzione ora**; interruttore **per progetto / per bot**; righe di riepilogo richiudibili («cortex: 4, 1 urgente»); azioni in linea; «Non disturbano» in fondo.
- Barra 1: badge Attenzioni (solo quelle che disturbano), **In corso** con il conteggio.
- **Impostazioni**: Aspetto (temi con anteprima + temi personalizzati importati), Chat, Terminale, Agenti (registro come Swift, rilevamento), Dati (cartella, stato scrivibile, motivo).

## Criteri di accettazione

1. `cargo test`: persistenza e versioni di `attentions.json`, deduplica, risoluzione, sorgenti T3 simulate; registro «in esecuzione» con chi ha avviato e Stop.
2. Tema personalizzato: un JSON di tema valido (fixture nello schema Swift) si importa e si applica; uno non valido dà l'errore come `DesignTokens.validate`.
3. vitest: raggruppamento per progetto/bot, conteggi «N, M urgenti», badge solo per quelle che disturbano.
4. Smoke `CORTEX_SMOKE=attention`: un terminale finto che suona la campanella crea un'Attenzione, persistita, risolvibile.

## Rischi

Troppe Attenzioni: deduplica per sorgente e scadenza delle informative.
