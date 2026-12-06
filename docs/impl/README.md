# Spec di implementazione Cortex Tauri

| File | Round |
|---|---|
| `00-regole-comuni.md` | regole valide per tutti i round |
| `T0-scaffold.md` | scaffold Tauri 2, cartella dati protetta, temi, guscio a due barre |
| `T1-progetti-chat.md` | progetti e chat di progetto stabili (priorità) |
| `T2-terminale-sessioni.md` | terminale (scheda accanto alla chat) e Sessioni worktree/diff |
| `T3-attenzioni-impostazioni.md` | Attenzioni unificate, In esecuzione ora, Impostazioni |
| `T4-file-note.md` | albero dei file, CodeMirror 6, note da template |
| `T5-bot-cartella.md` | bot come cartella, creazione, memoria, trigger, scala a 50 |
| `T6-mappa-agenti.md` | mappa del sistema agentico, Marketplace |
| `T7-pipeline.md` | pipeline di cooperazione (cancelli, notaio, «Leggi con l'AI») |
| `T8-parita-release.md` | parità, misure, release, installazione |
| `T9-correzioni.md` | tabelle Markdown GFM; origine marketplace distinta dal luogo di esecuzione |
| `T10a-chat-terminale.md` | una chat = una sessione di Claude con due viste (Chat · Terminale); passo zero; pausa e tetto dei terminali agente; cartella occupata → nuova Sessione |
| `T10b-terminale-tema.md` | colori del tema nel terminale (palette ANSI, tema ANSI di Claude); i tuoi messaggi riconoscibili, ⌘↑/⌘↓ |
| `T11-ripresa.md` | riparti da dove eri: finestra, posto, tab/chat/file/terminale per progetto e bot; nessun processo all'avvio; avviso cartella dati in `/tmp` |

Piano: `../piano-tauri.md` rev. 3. Bot: `../spec-bot-v1.md` rev. 2.

**Default, modificabili** (da confermare con Francesco): MEMORY.md «propone e approvo io»; nome «Sessioni»; terminale come scheda accanto alla chat; niente sidebar unica; bot in `<data>/bots/<slug>/`; pipeline in `.cortex/pipelines/` nel repo; archiviazione automatica delle chat dopo 4 giorni; nessuna lettura dei file utente globali (`~/.claude/…`) nella mappa agenti; app Tauri in sola lettura sui dati reali fino a T8; bundle id `dev.mondora.cortex.tauri`; terminale agente in pausa dopo 30 min di inattività, al massimo 6 vivi; all'avvio i terminali tornano in pausa, «Riapri i terminali che erano vivi» spento.
