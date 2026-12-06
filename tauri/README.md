# Cortex Tauri

L'app Cortex rifatta in Tauri 2 (React nel WebView, Rust per file e processi). Spec: `../docs/impl/`
(regole comuni in `00-regole-comuni.md`, un file per round). Piano: `../docs/piano-tauri.md`.

**Status: round T13b**: **the code speaks English**. Try it by hand in «Try T13b by hand»; what stays
Italian (on disk, shared with Swift, read back) is in «Names kept for compatibility»; deviations in
«Deviations from the T13b spec». The docs (this README included, T13c) are still mostly Italian.
1. **Comments and doc comments are English** in `src/`, `src-tauri/src`, `src-tauri/tests` (fixtures
   included: `fake-claude`, the Swift generators), `scripts/`, `Cargo.toml`, `build.rs`,
   `vite.config.ts`. The embedded hook and shell-integration scripts that Cortex writes to disk have
   English comments too (same code).
2. **Identifiers are English** where the rename is local: every Rust test function (382 renamed, same
   count), locals and helpers in Rust, TS and the scripts, the `NotaryKind` and `Verdict` variants
   (`Run`, `Step`, `Gate`, `Challenge`, `Question`, `Where`; `Accepted`, `Rejected`) with
   `#[serde(rename = "giro")]`… so the stored values do not change; the smoke mode `riposo` is now
   `idle` (the old name is still accepted).
3. **Script messages are English**: every smoke script, `misure-t8.sh` and `passaggio-dati.sh` (its
   flags, marker and file names unchanged).
4. **Check**: `scripts/check-english.sh` (node, `scripts/check-english.mjs`) fails on any comment,
   Rust function name, vitest title or script message that looks Italian, except the compatibility
   names; `scripts/smoke-t13b.sh` runs it and proves it bites on planted Italian.

Round T13a: **the interface speaks English**. Try it by hand in «Try T13a by hand».
1. **Every visible string is English**: navigation, pages, empty and error states, buttons,
   `aria-label`s and tooltips (catalog for the navigation and the shared labels in `src/ui/labels.ts`,
   glossary in `UI.md`), and what Rust sends to the screen: `CortexError` messages, warnings,
   Attention titles and details, notices, bot tool results, Session and terminal states, notary
   entries of new runs, bot templates. Dates use the English locale.
2. **Nothing persisted changes**: on-disk keys, enum values, file and folder names, markers, IPC
   names and stored codes stay as they are; existing Italian data is read and shown as it is. Where a
   stored code was shown as is (notary kinds, lock kinds, permission grants), the UI now maps it to an
   English label. Where Cortex both writes and reads a text (bot log fields, SOUL.md rules section,
   MCP tool argument names, questions.md), the reader accepts both languages.
3. **Prompts are English** and the bot no longer forces Italian: it answers in the language the user
   writes in. «From now on …» and the old «d'ora in poi …» both make a rule proposal.
4. **Checks**: after every vitest test, nothing on screen may look Italian except the fixture data
   (`src/ui/italian.ts`, `src/test/setup.ts`); `labels.test.tsx` adds it to the glossary check;
   `tests/english_errors.rs` scans every string literal of `src-tauri/src` (every `CortexError`
   constructor included) and builds real errors; the `english` smoke walks 18 screens of the real
   window (`scripts/smoke-t13a.sh`: `{"smoke":"ok","italianStrings":0,"screens":18}`).

Round T12: **«Running» says who started what, and bot Sessions become proposals**.
Details in «Who started what (T12)»; try it by hand in «Try T12 by hand».
1. **Who, what, where.** Every item of «Running» (the page, the «Running now» strip, the agentic
   map's list) has three lines: the title without repeating the program («Claude Code», «T10 review ·
   Claude Code»); who started it, by name and clickable to the source («by you», «by bot Reviewer»,
   «from chat "Spec T10"», «by pipeline Release, step 3», «by the 9:00 schedule», «by agent x»); where
   (project · project folder or `cortex/<slug>` · for how long). «Group by who started it» groups by
   You · Bots · Pipelines · Schedules · Other with counts. The bar-1 badge tooltip: «2 running: 2
   terminals started by you». Names are resolved in Rust when the list is read
   (`src-tauri/src/starter_names.rs`): a renamed bot shows its new name, a deleted one «a bot», never
   an id.
2. **Bot Sessions are proposals.** `cortex_start_session` is a `botProposal` Attention («Reviewer wants
   to start a Session in alfa: fix the tests», with the agent, Approve/Reject) in «Ask», «Accept
   edits» and «Approve for me»; only «Full access» starts directly. The bot gets a structured result
   (`status: "pendingApproval"`, `proposalId`, also as MCP `structuredContent`); identical calls
   while pending return the same proposal. Approve starts the Session exactly as before, started by
   the bot; Reject starts nothing and the bot reads «Rejected by the user: no Session was started.» in
   its next turn. The bot settings card says so in one line.

Round T11: **riparti da dove eri**. Dettagli in «Riparti da dove eri (T11)»; il passo zero
resta **da verificare a mano** (i sei punti più la nota T11, coi comandi, in «Passo zero (da verificare a
mano)»).
1. **Il posto.** Cortex si riapre sul progetto (o bot, o pagina) dove eri, e ogni progetto e bot ricorda
   il suo tab (Chat, Terminale, File, Agenti, Sessione), il tab della barra 2, la chat, il terminale, la
   Sessione, il file aperto e quello accanto alla chat. Tutto in `<data>/tauri-state.json`, scritto da
   Rust 500 ms dopo l'ultimo cambio e alla chiusura, in modo atomico. Senza il file si parte da
   `lastLocation` (che si legge ancora ma non si aggiorna più).
2. **Ricadute senza errori.** Ciò che non c'è più scende di un livello: chat eliminata → l'ultima attiva
   (una archiviata si riapre); file sparito → tab File con l'albero e la riga «… non c'è più»; terminale
   chiuso → l'elenco; Sessione unita o scartata, o assente → tab Chat; progetto o bot spariti → il primo
   progetto. File illeggibile → copia accanto e si riparte dai predefiniti.
3. **Nessun processo riparte da solo.** I terminali vivi alla chiusura tornano «in pausa · riavvio», con
   Riapri. Impostazioni › Terminale › «**Riapri i terminali che erano vivi**» (spento di serie): acceso,
   aprendo il progetto ripartono, il più recente per primo, fino al tetto degli agenti di T10a (Claude
   con `--resume <id>`).
4. **La finestra** si apre già nella posizione e misura dell'ultima volta (decise in Rust prima di
   crearla, con l'API di Tauri, nessun plugin), massimizzata o a schermo intero se lo era; fuori da ogni
   schermo → centrata sul principale, ridotta se serve.
5. **Cartella dati** in Impostazioni › Dati, con «Mostra nel Finder». Se sta sotto `/tmp`,
   `/private/tmp` o `$TMPDIR`: riga gialla lì e un banner chiudibile (mai negli smoke).

T10b: **il terminale prende il tema, e trovi i tuoi messaggi**. Dettagli in
«Terminale: tema e segni (T10b)»; i punti 5 e 6 del passo zero (tema di Claude) sono **da verificare a
mano**, coi comandi in «Passo zero (da verificare a mano)».
1. **Palette dal tema.** I 16 colori ANSI, lo sfondo, il cursore, la selezione e la barra di scorrimento
   vengono dal tema del progetto (Cortex, TeamSystem, SacredSpace, chiari e scuri, e i personalizzati),
   con `minimumContrastRatio` 4,5. Un tema importato può dare i suoi con la chiave `terminal`.
   Impostazioni › Terminale › **Colori**: «Dal tema» o «Classici» (xterm puro), con l'anteprima. Il
   terminale ha il bordo e i margini del riquadro.
2. **Claude usa i colori del tema** (interruttore, acceso): il file `--settings` del terminale Claude
   porta `"theme": "light-ansi"` o `"dark-ansi"` secondo la variante effettiva, così la TUI usa la
   palette sopra. Il tema personalizzato via plugin (punto 6) è pronto ma spento.
3. **Segni sulle righe tue.** Shell zsh, bash e fish: integrazione OSC 133 dalla cartella dati
   (`<data>/shell-integration/`, mai un file dell'utente), barretta d'accento a ogni comando, rossa se è
   uscito con errore. Claude: barretta sulle righe `❯ `, un ripiego che si spegne da solo se la TUI non le
   scrive. **⌘↑/⌘↓** saltano fra i segni; nella ricerca (⌘F) «**Solo i miei**» cerca solo lì.

T10a: **la chat che diventa terminale, un tetto ai processi agente, la cartella
occupata**. Dettagli in «Chat e terminale (T10a)»; il **passo zero** (che cosa regge il CLI vero) è
**da verificare a mano** da Francesco: i sei punti, con i comandi, in «Passo zero (da verificare a mano)».
1. **Una chat, due viste.** «Continua nel terminale» (menu della chat e piè) apre la TUI di Claude Code
   nel PTY sulla **stessa sessione** (`--resume <id>` se la chat è iniziata, altrimenti `--session-id
   <id>`), nella stessa cartella, con `--permission-mode` dalla modalità e `--model` se impostato; in
   Modifica prende il lock come in T2. Mentre il terminale vive la chat mostra «Aperta nel terminale ·
   Vai al terminale · Torna alla chat» col compositore spento, e `send_chat` risponde `sessionBusy`.
   «Torna alla chat» (o `/exit`, crash, SIGKILL) chiude il PTY, libera proprietario e lock, chiude il
   **tratto** (`terminalSpans`) e il turno dopo parte con `-p --resume <id>`. Un registro in memoria
   (`claude_session/owner.rs`, guardia con `Drop`) garantisce **un solo processo vivo per sessione**.
   I turni del terminale arrivano nella chat (`via: "terminal"`) dagli **hook** di Claude Code iniettati
   con `--settings` e scritti da `cortex-hook` in `<data>/terminal-turns/`; il transcript di Claude non
   si legge mai. Un terminale Claude aperto da zero diventa una chat alla prima riga.
2. **Pausa e tetto.** Un terminale agente che aspetta te da N minuti (30, Impostazioni › Terminale, 5–240
   o «mai») e non è a schermo va **in pausa** (processo chiuso, record con `stopReason: "idle"`,
   «Riapri» riprende con `--resume`). Al massimo 6 terminali agente vivi (1–20): oltre, va in pausa il più
   fermo (`stopReason: "limit"`, avviso «Messo in pausa … · Riapri»); se lavorano tutti, `agentLimit` con
   l'elenco e Ferma accanto a ciascuno, e nessun processo si chiude. Le shell e i turni di chat non
   contano. Per Claude «aspetta te» viene dagli hook (`Stop`, `Notification` `idle_prompt` /
   `permission_prompt`, che crea anche un'Attenzione); per gli altri agenti dal silenzio.
3. **Cartella occupata: prima una nuova Sessione.** Terminale agente: «Apri in una nuova sessione»
   (predefinito, crea `cortex/<slug>` con `create_workspace_session` e prende il lock della worktree),
   «Parti comunque nella cartella del progetto» (il `force` di prima), «Annulla». Chat in Modifica: «Usa
   una nuova sessione» o «Questo turno in sola lettura», mai scrittura senza lock. La conferma conta i file
   modificati che la worktree non avrà; senza git niente Sessione, e lo dice. Una chat già iniziata che
   passa alla Sessione, finché il punto 4 del passo zero non è verificato, **riparte con un riassunto**
   (nuova chat e nuova sessione di Claude nella worktree; la vecchia resta com'era).

T9: **correzioni**, nessuna funzione nuova.
1. **Tabelle GFM** ovunque si rende Markdown: chat (messaggio finito e in streaming: la tabella diventa
   blocco quando si chiude con una riga vuota, prima resta testo) e note in **Live** e **Lettura**
   (anche il file accanto alla chat, che è lo stesso editor); in **Sorgente** restano i `|`. Allineamenti
   `:---` / `:---:` / `---:`, `codice`, grassetto e corsivo nelle celle; mai HTML dell'utente nel DOM.
2. **Origine e luogo** degli agenti e dei plugin sono due campi distinti (`origin`: `repo` |
   `marketplace`; `location`: `local` | `remote` | `missing`), in mappa, dettaglio, Marketplace,
   inventario di «Leggi con l'AI» e nodi della lavagna. Un plugin abilitato nel progetto con i file nella
   **cache dei plugin di Claude Code** (`$HOME/.claude/plugins`, solo quella) è «da marketplace X ·
   locale»: si legge, i suoi agenti entrano nella mappa, nell'inventario e nei giri della pipeline.
   «remoto» si dice solo di ciò che gira fuori. Dettagli e limiti sotto, «Plugin installati (T9)».
3. **Uniformità dell'interfaccia** (secondo passaggio): glossario unico in `src/ui/labels.ts`, da cui
   vengono tutte le voci di navigazione (barra 1 e 2, tab, briciole, `h1`, `aria-label` di quelle
   regioni). Un livello non ripete il padre: niente più Chat › Chat («Nessuna chat, ancora» o il titolo
   della chat, «Nuova chat» per il titolo predefinito), File › File, briciole Agenti › Agenti (sotto il
   tab si torna con «‹ Mappa»), tab «Nuova sessione» uguale al titolo (il tab è «Sessione»). Stesso
   ordine dei tab ovunque: **Chat · Terminale · File · Agenti** (la barra 2 e il bot saltano Terminale;
   il riquadro del bot ha Impostazioni in coda, e nella barra del bot la voce è «Impostazioni», non
   «Impostazioni bot»). Sentence case al posto del maiuscoletto. Inventario prima/dopo in
   **[`UI.md`](UI.md)**; test in `src/test/labels.test.tsx`, controllo dal vivo nello smoke T9.

Build **Release di T9** in `src-tauri/target/release-t9/release/bundle/macos/Cortex Tauri.app` (quella
in `target/release/bundle/` era in uso da Francesco: non sovrascritta). Si prova come una nuova istanza,
con `CORTEX_DATA_DIR` nuovo in `/tmp` (vedi «Provare tabelle e plugin locali a mano (T9)»).
La Release di T9 è del primo passaggio: il secondo (uniformità) non è stato ricostruito in Release (si
prova col binario di debug, stessa riga di comando).

T8: **parità, release, passaggio ai dati veri** (preparato, **non** eseguito).
Checklist di parità riga per riga del piano §4 in **[`PARITA.md`](PARITA.md)** (stato, test che lo
prova o prova a mano, gap: manca solo l'elenco dei **wikilink** sotto le note; da firmare). **Andata e
ritorno con Swift** su una cartella dati completa in `/tmp`: gli store Swift veri (`ProjectStore`,
`ConversationArchive`, `ChatPermissionDefaults`, compilati da `src-tauri/tests/fixtures/swift/genera-t8.swift`)
scrivono, Tauri legge senza perdite, ci lavora (migrazione pre-v11, una chat nuova con un turno del
Claude finto, rinomine, archivio, permessi, un terminale, Sessione interrotta, impostazioni) e
riscrive; Swift rilegge tutto e lo **riscrive identico byte per byte**. **Verifica dei dati**
(`cortex-tauri --verifica-dati <cartella>`): legge e decodifica ogni file con i decoder dell'app, senza
scrivere nulla. **Script del passaggio** `scripts/passaggio-dati.sh` (prova per default; con
`--esegui` backup completo e datato con impronta SHA-256, verifica del backup, poi, con `--abilita`, il
marcatore `tauri-scrittura.json` che accende la scrittura; `--disabilita`, `--ripristina`). In
Impostazioni › Dati l'interruttore **«Scrivi sui dati reali»**: spento e protetto come prima; si
accende solo dallo script, dall'app si può solo spegnere. **Build Release** firmata ad hoc: `.app` da
10,3 MB, primo disegno ~285 ms (ma fino a 1,17 s al primo avvio dopo una build), RAM a riposo 112 MB (footprint; misure sotto). Nessuna installazione
fatta: i passi da approvare sono in «Passaggio ai dati veri».

T7: **pipeline di cooperazione agentica** (non CI). Una pipeline è un grafo in
`.cortex/pipelines/<id>/pipeline.json`: passi di agenti (definizioni della cartella) o di bot, frecce di
**consegna** e di **sfida**, **cancelli** HITL (decidi tu), HOTL (guardi e puoi fermare; al timeout
passa) e COMMAND (un comando nel repo: passa se esce 0), con controllo IN (blocca chi viene dopo) o ON
(guarda da sopra). Accanto, `spec.md` (specifica viva, entra in ogni prompt) e `questions.md` (domande
bloccanti, ognuna con un default). Il motore è in Rust, guidato dagli eventi: un passo di agente è un
turno di Claude Code (sola lettura, o Edit/Write nel **worktree** del giro per i passi `edit`; mai
Bash) con la definizione dell'agente come system prompt; un passo di bot è un giro del bot (T5); le
consegne indipendenti girano in parallelo; una sfida («SFIDA: …») fa rifare il passo sfidato una volta.
Budget di turni e di tempo. Cortex fa da **notaio**: ogni giro ha `notary.jsonl` in catena SHA-256
(verificabile, una voce alterata/tolta/spostata si vede) e «Dove siamo, adesso». I cancelli in attesa
sono **Attenzioni** (Approva/Respingi anche da lì) e il giro sta in **«In esecuzione ora»** con Ferma.
UI: dalla mappa di T6, la **lavagna** (layout calcolato dal grafo, frecce verdi sulle consegne fatte,
sfide tratteggiate), il notaio a lato, il nodo scelto, la linea del tempo, spec e questions.md (Tieni il
default / Rispondi), gli ultimi giri, **Avvia** (conferma se ci sono comandi) e Ferma. **«Leggi con
l'AI»** parte dalla mappa di T6: inventario, un turno in sola lettura che propone una pipeline (JSON),
id esistenti conservati, **validazione di Rust** prima di Accetta (anche dopo ogni Modifica), debolezze
trovate (dell'AI e di Cortex). La «Fonderia» è solo un esempio nei test e nei dati di prova.

T6: **mappa del sistema agentico**. La scheda **Agenti** del riquadro di un progetto
(e di una cartella bot) mostra cosa c'è davvero nella cartella: istruzioni (`CLAUDE.md` anche annidati,
`AGENTS.md`, `QWEN.md`, `GEMINI.md`, `.cursor/rules`), agenti (`.claude/agents`, `.qwen/agents`; Codex e
Gemini «da verificare»), comandi, skill, hook, server MCP (`.mcp.json` e gli equivalenti di Cursor, Qwen,
Gemini, Codex), plugin e marketplace del repo, pipeline, con conteggi, percorsi, badge di piattaforma e
avvisi; in cima **In esecuzione ora** del solo progetto; stato vuoto «Nessun sistema agentico trovato».
Dettaglio di un agente: Configurazione (frontmatter + file grezzo modificabile, salvataggio con conferma
e banner di conflitto: niente sovrascritto), Provenienza, **Usato da** (chat, bot, Sessioni, pipeline e
altri agenti che lo citano, dai dati veri), Memorie con ricerca, **Giri recenti** (registro «in
esecuzione» di T3 con i giri finiti, Sessioni, registro dei bot). **Marketplace**: installati/
disponibili, Installa e Rimuovi con conferma (solo `.claude/settings.json` del progetto), Aggiorna
spento. **Prova di connessione MCP** solo su richiesta e con conferma. Barra 2 › Agenti: ingresso alla
mappa con i conteggi e i primi agenti. La scansione legge **solo dentro la cartella** (mai `~/.claude/`,
link compresi), gira fuori dal thread della UI e si rifà a ogni `agentic-changed` dall'osservatore di T4.

T5: **bot come cartella**. Ogni bot è `<data>/bots/<slug>/` (`bot.json`, `SOUL.md`,
`MEMORY.md`, `istruzioni/`, `registro/`, `chats/`) e si apre come un progetto: barra 2 con File, Agenti
(giri, coda, registro, compiti) e Chat, più **Progetti abilitati** (le stesse spunte della sezione Bot
nella barra del progetto) e **Impostazioni bot** (modulo su `bot.json` e file grezzo, SOUL con
**Cronologia** e Ripristina, MEMORY con le voci in attesa o scritte da sole, Pausa/Duplica/Archivia/
Elimina nel Cestino). Barra 1: icone rotonde solo per i bot fissati, al lavoro o che cercano te,
«Tutti i bot (N)» (cerca, filtri per gruppo, progetto e stato, fissa, «inattivo da 3 settimane:
archiviare?»), «+ Nuovo bot» (foglio a passi: template o «Descrivilo a parole», nome e aspetto,
piattaforma con la tabella delle capacità, permessi e memoria, progetti nessuno spuntato, trigger,
SOUL). Un turno di bot lancia Claude Code **in sola lettura** nella cartella del bot, con un server
MCP `cortex_*` **solo per quel turno** (stdio, attraverso un relay dell'app verso un socket del
turno): legge stato e contenuti dei progetti abilitati, avvia Sessioni, apre terminali, scrive in
chat, propone, passa compiti ad altri bot, ricorda. La **matrice modalità × azione** (spec bot §6.2)
decide: fatto, proposta da approvare (Attenzione) o rifiutato. Memoria «propone e approvo io»
(predefinita) o «scrive da sola» con Annulla; «d'ora in poi …» in chat → proposta di regola per
SOUL.md con diff, Applica/Scarta. Orari cron con un solo timer, budget giornaliero, coda per progetto
(«Bot contemporanei: N di [– M +] · in coda: K»), compiti tra bot con al massimo 3 passaggi a catena.

T4: scheda **File** di un progetto: albero (fuori dal thread della UI, cartelle
vuote comprese, cartella «Note» con tutti i `.md`), filtro per nome/titolo/tag, tastiera, briciole,
recenti, **⌘P** fuzzy (in Rust). Note in **CodeMirror 6** con **Live** (marcatori nascosti fuori dalla
riga del cursore, titoli stilizzati, decorazioni solo sul viewport), **Sorgente** e **Lettura**;
autosalvataggio (~1 s) con controllo di conflitto sull'impronta, banner «il file è cambiato su disco»
(Ricarica / Mantieni la mia / Salva come copia), file sparito che resta nell'editor, rinomina che segue
la nota (anche un `mv` fatto fuori), codifica/BOM/a capo conservati; codice in sola lettura con
evidenziazione leggera; binari e file troppo grandi senza anteprima; **nuova nota da template** per
tema. **@file** nel compositore (stessa ricerca di ⌘P, il file entra come percorso tra backtick) e
**file affiancato** alla chat (riquadro diviso ridimensionabile, chiudibile; i percorsi tra backtick
nei messaggi lo aprono). Regole **Bash e MCP dei permessi più strette** di Swift (sotto, «Permessi»).

T3: **Attenzioni** (`attentions.json`, una per sorgente, risolvibili) create dalle
sorgenti vere: terminale (campanella, 8 s di silenzio), chat non a schermo (errore, permesso
rifiutato), Sessione (pronta, fallita). Registro **«In esecuzione ora»** (turni di chat, agenti nei
terminali, Sessioni; tipi pronti per bot e pipeline) con chi l'ha avviata, da quanto e Ferma. Pagina
Attenzioni (in esecuzione in testa, per progetto o per bot, righe di riepilogo che si aprono, azioni sul
posto, «Non disturbano» in fondo), badge nella barra 1 (solo ciò che disturba) e «In corso» col numero.
Impostazioni a sezioni (Aspetto, Chat, Terminale, Agenti, Dati) e **temi personalizzati** importati e
applicati, validati come `DesignTokens.validate`.

T2: **terminale** come scheda accanto alla chat (Chat · Terminale), con shell di login
o agenti (Claude, Codex, Qwen, Gemini, Grok, personalizzato), più terminali per progetto, xterm 6 con
WebGL e ripiego automatico al DOM, ⇧Invio = ESC+CR, Riapri (Claude con `--resume`), ricerca,
copia/incolla. Poi le **Sessioni**: worktree su `cortex/<slug>`, agente al lavoro nel worktree, log dal
vivo, diff a blocchi per file, Approva (`merge --no-ff`) e Scarta con conferma. Barra 2 › Agenti con
In esecuzione, Sessioni e Terminali. File `terminals/`, `terminal-settings.json`, `agents.json`,
`sessions.json` e `logs/` nel formato Swift, verificato nei due sensi con un generatore Swift.
T1: progetti e chat di progetto con Claude Code. T0: scaffold, cartella dati protetta, lock di istanza,
guscio a due barre, temi.

## Comandi

```sh
npm ci
npm run build                                # tsc + vite → dist/
npm test                                     # vitest
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cd ..
npm run tauri build -- --debug --no-bundle   # → src-tauri/target/debug/cortex-tauri
scripts/smoke-t0.sh                          # smoke isolato e protetto (solo /tmp)
scripts/smoke-t1.sh                          # la chat dal vivo con il Claude finto (solo /tmp)
scripts/smoke-t2.sh                          # terminale /bin/sh e Sessione con agente finto (solo /tmp)
CORTEX_DATA_DIR=/tmp/cortex-tauri-t3 scripts/smoke-t3.sh   # campanella → Attenzione su disco → risolta
scripts/smoke-t4.sh                          # scheda File: 2.000 note, primo fotogramma, tasti, osservatore (solo /tmp)
scripts/smoke-t5.sh                          # bot da template, abilitato, giro col Claude finto che chiama cortex_* (solo /tmp)
scripts/smoke-t6.sh                          # mappa agentica: conteggi, Usato da, conflitto, vuoto, 5.000 file (solo /tmp)
scripts/smoke-t7.sh                          # pipeline: Fonderia fino al primo cancello, «Leggi con l'AI» (solo /tmp)
scripts/smoke-t8.sh                          # passaggio su un HOME finto + andata e ritorno con Swift (solo /tmp)
scripts/smoke-t9.sh                          # tabelle nella nota, agente di plugin dalla cache finta, «Leggi con l'AI» (solo /tmp)
scripts/smoke-t10a.sh                        # chat → terminale → chat col Claude finto, hook e turni (solo /tmp)
scripts/smoke-t10b.sh                        # zsh con HOME finto: palette, due segni OSC 133 (uno d'errore), HOME intatto (solo /tmp)
scripts/smoke-t11.sh                         # due avvii: posto, file, finestra ripresi; shell «in pausa · riavvio», nessun processo ripartito (solo /tmp)
scripts/smoke-t12.sh                         # bot Session proposal: Attention, Approve, one worktree (only /tmp)
scripts/smoke-t13a.sh                        # 18 screens of the real window, no Italian on screen (only /tmp)
scripts/check-english.sh                     # no Italian in comments, Rust test names, vitest titles, script messages
scripts/smoke-t13b.sh                        # check-english on the tree + proof it catches planted Italian (only /tmp)
npm run tauri build                          # Release: src-tauri/target/release/bundle/macos/Cortex Tauri.app (firma ad hoc)
CARGO_TARGET_DIR=$PWD/src-tauri/target/release-t9 npm run tauri build   # Release in un'altra cartella (se quella sopra è aperta)
scripts/misure-t8.sh                         # dimensione, avvio e RAM a riposo del binario Release (solo /tmp)
```

`npm test` esegue i bench (streaming T1, CodeMirror T4) a parte, dopo gli altri test e uno alla volta:
misurano tempi al millisecondo e, in parallelo con i test di xterm, i picchi superavano le soglie.

Per provarla a mano, **sempre** con dati isolati:

```sh
CORTEX_DATA_DIR=/tmp/cortex-prova src-tauri/target/debug/cortex-tauri
```

### Provare la chat a mano

Con il **Claude finto** (nessuna rete, nessun account): cartella dati e progetto in `/tmp`.

```sh
mkdir -p /tmp/cortex-prova/progetti/alfa && echo '# alfa' > /tmp/cortex-prova/progetti/alfa/README.md
CORTEX_DATA_DIR=/tmp/cortex-prova \
CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
FAKE_CLAUDE_SCENARIO=tools \
  src-tauri/target/debug/cortex-tauri
```

Poi **+** in barra 1 → scegli `/tmp/cortex-prova/progetti/alfa` → **+ Nuova chat** → scrivi. Lo
scenario si cambia per un messaggio scrivendo `[scenario:nome]` nel testo: `ok`, `tools`, `denial`
(rifiuto di `Bash(echo ciao)`: prova Consenti), `session_missing` (al secondo turno: prova «Riparti
con un riassunto»), `silence` (aspetta 120 s il «bloccato?»), `crash`, `malformed`, `login_expired`,
`network`, `slow` (20 KB in streaming), `ignore_term` (Stop deve arrivare al SIGKILL).

Con il **Claude vero** basta togliere `CORTEX_CLAUDE_BIN` e `FAKE_CLAUDE_SCENARIO`: l'app cerca
`claude` nel PATH della shell di login. I dati di Cortex restano in `/tmp/cortex-prova`; Claude Code
lavora nella cartella del progetto scelto (in Lettura non scrive) e usa il suo account e la sua
`~/.claude` come da terminale.

### Provare terminale e Sessioni a mano (criterio 6)

Il criterio 6 (WebGL o DOM, nessun ghosting evidente con l'output di un agente) va verificato a mano:
non l'ho fatto io. Tutto in `/tmp`, con un HOME finto e un agente finto, mai il `claude` vero:

```sh
P=/tmp/cortex-prova-t2; rm -rf $P; mkdir -p $P/home $P/bin $P/progetti/alfa
cd $P/progetti/alfa && git init -q -b main && git config user.name Prova \
  && git config user.email prova@example.invalid && git config commit.gpgsign false \
  && echo '# alfa' > README.md && git add -A && git commit -qm iniziale && cd -
cat > $P/bin/agente-finto <<'SH'
#!/bin/sh
# Agente finto: tanto output colorato (per il ghosting), poi un file e un commit nel worktree.
[ "$1" = "--version" ] && { echo "agente-finto 1.0"; exit 0; }
i=1; while [ $i -le 400 ]; do printf '\033[3%dmriga %d di output dell agente finto\033[0m\n' $((i % 7 + 1)) $i; i=$((i+1)); sleep 0.01; done
printf 'ciao\n' > pagina.md && git add -A && git commit -qm "Pagina" && echo fatto
SH
chmod +x $P/bin/agente-finto
cat > $P/agents.json <<JSON
{ "providers" : [ { "arguments" : [ "{prompt}" ], "environment" : {}, "executable" : "$P/bin/agente-finto", "kind" : "custom", "name" : "Agente finto" } ], "version" : 1 }
JSON
echo '{ "shellPath" : "/bin/sh" }' > $P/terminal-settings.json
env HOME=$P/home SHELL=/bin/sh GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 \
  CORTEX_DATA_DIR=$P CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  src-tauri/target/debug/cortex-tauri
```

Poi: **+** in barra 1 → `/tmp/cortex-prova-t2/progetti/alfa` → scheda **Terminale** → *Nuovo
terminale › Shell* (o *Agente finto*). Nella barra del terminale l'etichetta **WebGL** o **DOM** dice
il renderer (passandoci sopra, il motivo del ripiego). Prove: `for i in $(seq 2000); do echo "riga
$i"; done`, ridimensionare la finestra, ⇧Invio, ⌘F, chiudere con il programma vivo (conferma),
Impostazioni › Terminale › WebGL spento (vale per i terminali nuovi). Sessioni: barra 2 › Agenti ›
**Nuova sessione** → un task qualsiasi → l'agente finto scrive 400 righe a colori nel log e committa
`pagina.md` → diff → **Approva e unisci** (o **Scarta**). Con `CORTEX_AGENTS_PATH=/usr/bin:/bin` gli
agenti veri non si trovano: compare solo l'agente finto, e «Claude» nel terminale è il finto.

### Provare Attenzioni, «In corso» e Impostazioni a mano (T3)

Con la stessa cartella di `smoke-t3.sh` (dopo averlo eseguito c'è già il `gemini` finto che suona la
campanella):

```sh
HOME=/tmp/cortex-tauri-t3-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t3 src-tauri/target/debug/cortex-tauri
```

Progetto alfa › Terminale › `+` › Gemini: il finto suona e tace. Torna alla chat (il terminale non è più
a schermo) e aspetta 8 s, o passa a un'altra app: compare l'Attenzione «Gemini» ti aspetta, badge nella
barra 1; «In corso» mostra il terminale con Ferma. Apri → torni al terminale e l'Attenzione si risolve.
Un tema: Impostazioni › Aspetto › Importa tema… con un JSON in `/tmp` (es. una copia del campione in
`ipc-samples/boot-info.json`, la chiave `tokens` di «Notte blu»); un JSON senza `id` dà «Manca la
chiave «id».».

### Provare file e note a mano (T4)

Con la stessa cartella di `smoke-t4.sh` (dopo averlo eseguito: progetto `note` con 2.000 note, una da
200 KB e una da 2 MB):

```sh
HOME=/tmp/cortex-tauri-t4-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t4 src-tauri/target/debug/cortex-tauri
```

Progetto «note» → scheda **File** (in alto) o barra 2 › File. Prove: filtro («0042», un titolo, il tag
`c3`), ↑↓ → ← Invio nell'albero, ⌘P e ⌘Invio (accanto alla chat), `big/2m.md` (apertura e scrittura),
Live/Sorgente/Lettura, **Nuova nota** (il template del tema per primo; cambia tema al progetto nella
barra 2 per vedere gli altri in testa). Conflitto: scrivi in una nota e, entro un secondo, da un
terminale `echo altro >> /tmp/cortex-tauri-t4/progetti/note/watch.md` → banner. Osservatore: con la
nota aperta e salvata, modificala da fuori → si aggiorna; `mv` della nota aperta → la segue. In chat:
`@wat` → Invio → `` `watch.md` `` nel messaggio; un percorso tra backtick in una risposta (es. scenario
`ok` del finto) si apre accanto; il separatore si trascina o si sposta con ← →.

### Provare i bot a mano (T5)

Con la stessa cartella di `smoke-t5.sh` (dopo averlo eseguito c'è già il bot «Tester», abilitato sul
progetto «prova», con un giro nel registro, una proposta e una memoria in attesa). Sempre il Claude
finto, Cestino finto in `/tmp`:

```sh
HOME=/tmp/cortex-tauri-t5-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=bot_mcp \
  FAKE_CLAUDE_MCP=/tmp/cortex-tauri-t5-mcp-in.jsonl CORTEX_TRASH_DIR=/tmp/cortex-tauri-t5-cestino \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t5 src-tauri/target/debug/cortex-tauri
```

Prove: Attenzioni (la proposta «Aggiorna il README»: Approva la registra; la memoria in attesa:
Approva la scrive in MEMORY.md); barra 1 › Tester → barra 2 › Agenti › **Esegui ora** (ogni giro
del finto ripete le richieste di `FAKE_CLAUDE_MCP`: proposta, rifiuto su «altro», memoria) → Registro;
Chat del bot: scrivi «d'ora in poi rispondi corto» → la proposta di regola compare sopra la chat,
**Applica** → Impostazioni bot › SOUL · Cronologia ha la versione di prima, **Ripristina**;
Impostazioni bot › Memoria (interruttore «scrive da sola», Annulla); barra del progetto «prova» ›
sezione Bot: la spunta del Tester e «Bot contemporanei: 0 di [– 2 +]»; **+ Nuovo bot** (Codex e gli
altri sono «da verificare» e non si scelgono); «Tutti i bot» › Elimina finisce in
`/tmp/cortex-tauri-t5-cestino`. Senza `FAKE_CLAUDE_SCENARIO=bot_mcp` il finto risponde senza usare
gli strumenti (scenario `ok`).

### Provare la mappa agentica a mano (T6)

Con le cartelle di `smoke-t6.sh` (dopo averlo eseguito ci sono i progetti «ricco», «minimale», «vuoto»
e «grande» in `/tmp`, la chat «Giro col revisore» e il bot Tester abilitato su «ricco»). HOME finto con
un `~/.claude/agents/utente.md` che **non** deve comparire:

```sh
HOME=/tmp/cortex-tauri-t6-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude CORTEX_TRASH_DIR=/tmp/cortex-tauri-t6-cestino \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t6 src-tauri/target/debug/cortex-tauri
```

Prove: «ricco» › riquadro **Agenti** (schede, badge Qwen, `.claude/agents/utente.md` che porta in HOME
scartato); clic su **revisore** → Usato da (chat e bot), Memorie (cerca «pagamenti»); modifica il file
grezzo, cambia `/tmp/cortex-tauri-t6-ricco/.claude/agents/revisore.md` da un altro terminale, **Salva** →
banner «il file è cambiato su disco: non ho sovrascritto niente» (Ricarica dal disco / Mantieni la mia);
server **docs** → «Prova la connessione» chiede conferma (il server della fixture fa solo `touch
/tmp/cortex-tauri-t6-mcp-partito` e chiude: la prova finisce in errore, e il file segnala che è
partito *solo* su richiesta); «vuoto» › Agenti → stato vuoto; barra 1 › Tester › Agenti → mappa della
cartella del bot (SOUL.md e MEMORY.md tra le istruzioni). Per il Marketplace serve un
`.claude-plugin/marketplace.json` nel progetto (vedi `ricco()` in `src-tauri/tests/agentic.rs`).

### Provare le pipeline a mano (T7)

Dopo `scripts/smoke-t7.sh` c'è la «Fonderia» in un repo git in `/tmp/cortex-tauri-t7-fonderia`, con
un giro fermato e la pipeline «Revisione di sicurezza» accettata. Claude finto con lo scenario
`pipeline` (risponde «Consegna di <nodo>: fatto.»; `FAKE_CLAUDE_STEPS=<cartella>` con `<nodo>.txt`,
`.exit`, `.sleep` per cambiare risposta, esito, durata, ad es. una riga `SFIDA: …` nell'uscita di `sec`):

```sh
HOME=/tmp/cortex-tauri-t7-home CORTEX_AGENTS_PATH=/usr/bin:/bin GIT_CONFIG_GLOBAL=/dev/null \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude CORTEX_TRASH_DIR=/tmp/cortex-tauri-t7-cestino \
  FAKE_CLAUDE_SCENARIO=pipeline FAKE_CLAUDE_PROPOSAL=/tmp/cortex-tauri-t7-proposta.txt \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t7 src-tauri/target/debug/cortex-tauri
```

Prove: «fonderia» › **Agenti** › scheda Pipeline › «Fonderia…» → lavagna; **Avvia** chiede conferma
(c'è `sh scripts/deploy-prova.sh`); il piano finisce, «Validatore del piano» aspetta (Attenzione
urgente, voce in «In corso»); **Approva** → AIEngineer scrive nel worktree, poi AIInformationArchitect
e AICyberSec in parallelo; «Validatore UX» resta bloccato da q2 in questions.md finché non premi
**Tieni il default** o **Rispondi**; g-sec aspetta te; il deploy esce 3 finché non crei
`/tmp/.cortex-worktrees/fonderia/<worktree>/deploy-ok`, e il giro si ferma lì con l'uscita in
`runs/<giro>/g-deploy.log`. **Ferma** in qualsiasi momento; a fine giro la Sessione del worktree
compare tra le Sessioni (pronta da rivedere o interrotta). Notaio: **Verifica**; cambia un carattere in
`.cortex/pipelines/fonderia-cloudflare/runs/<giro>/notary.jsonl` e riverifica → «La voce N è stata
alterata». **Leggi con l'AI** (dalla mappa o dalla pagina) → inventario, proposta da
`FAKE_CLAUDE_PROPOSAL`, Modifica (togli un passo: rivalida), Scarta, Accetta.

### Provare tabelle e plugin locali a mano (T9)

Dopo `scripts/smoke-t9.sh` ci sono il progetto «bottega» in `/tmp/cortex-tauri-t9-bottega` (nota
`note/costi.md` con una tabella, plugin `revisori@bottega` abilitato) e un HOME finto con la cache dei
plugin (`/tmp/cortex-tauri-t9-home/.claude/plugins`, più un `.claude/projects` trappola che non deve
comparire da nessuna parte). Con il binario di debug o con la Release di T9:

```sh
HOME=/tmp/cortex-tauri-t9-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude CORTEX_TRASH_DIR=/tmp/cortex-tauri-t9-cestino \
  FAKE_CLAUDE_SCENARIO=pipeline FAKE_CLAUDE_PROPOSAL=/tmp/cortex-tauri-t9-proposta.txt \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t9-prova src-tauri/target/debug/cortex-tauri
# Release: ".../target/release-t9/release/bundle/macos/Cortex Tauri.app/Contents/MacOS/cortex-tauri"
```

(`CORTEX_DATA_DIR` nuovo: aggiungi il progetto `/tmp/cortex-tauri-t9-bottega` dall'app, o copia
`/tmp/cortex-tauri-t9/projects.json`.) Prove: **File** › `note/costi.md` → tabella in Live (cursore
dentro: torna testo), Lettura (sempre tabella), Sorgente (i `|`); una chat il cui messaggio ha una tabella
(con il Claude vero, fuori da questa prova) la mostra come tabella. **Agenti** → «revisore-sicurezza»
con «da marketplace bottega · locale»; il dettaglio dice Origine: marketplace bottega · Luogo: questo
Mac; **Marketplace** → «bottega», plugin «revisori» con il contenuto letto dalla cache. **Leggi con
l'AI** → inventario con l'agente del plugin, proposta valida, nodo «rivedi» con l'origine; Accetta e
Avvia: il passo parte col Claude finto. **Etichette** (T9 §3): barra 2 con Chat · File · Agenti,
riquadro con Chat · Terminale · File · Agenti; in Chat senza chat il titolo è «Nessuna chat, ancora»
(mai «Chat»); in File nessun titolo «File» e le briciole partono da «bottega»; in Agenti le pagine sotto
la Mappa hanno solo «‹ Mappa»; Agenti › Nuova sessione apre il tab «Sessione» col titolo «Nuova
sessione». Per un progetto vero con i plugin installati da Claude Code
basta l'avvio normale (HOME vero): l'app legge solo `~/.claude/plugins` (`CORTEX_CLAUDE_PLUGINS_DIR`
per indicarne un'altra).

## Passaggio ai dati veri (T8: da approvare, non eseguito)

Niente di questo è stato fatto sui dati veri: la cartella `~/Library/Application Support/Cortex` non
è stata letta né toccata, l'app Swift non è stata toccata, nulla è installato. Sono i passi da
approvare e lanciare **a mano**, nell'ordine, dalla cartella `tauri/` del repo (branch `tauri`).

0. **Prima**, prove a mano di `PARITA.md` (con dati in `/tmp`) e firma della checklist.
1. Build Release: `npm ci && npm run tauri build`. Il bundle è
   `src-tauri/target/release/bundle/macos/Cortex Tauri.app` (firma ad hoc, nessuna notarizzazione).
2. **Chiudi l'app Cortex (Swift)** (⌘Q) e ogni Cortex Tauri aperto.
3. Prova, senza scrivere nulla: `scripts/passaggio-dati.sh`
   Controlla che Swift e Tauri siano chiusi (solo `ps`), legge e decodifica **ogni** file della cartella
   reale con i decoder di Tauri (sola lettura) e dice che cosa farebbe. Guarda gli errori: un file
   `corrupt` l'app lo metterebbe da parte con un backup accanto, uno `newer` lo lascerebbe stare;
   `legacy` (chat pre-v11) si migra da solo alla prima apertura, con backup.
4. Backup e verifica, senza ancora accendere la scrittura: `scripts/passaggio-dati.sh --esegui`
   Copia la cartella con `ditto` in `~/Library/Application Support/Cortex-backup-tauri/Cortex-<data>`,
   controlla che backup e dati abbiano la stessa impronta SHA-256 (prima e dopo la copia: se qualcuno li
   ha cambiati intanto si ferma), salva l'impronta in `Cortex-<data>.sha256` e il rapporto della
   verifica in `Cortex-<data>.verifica.json`. Se vuoi una seconda copia altrove, `--backup-in <cartella>`.
5. Accendi la scrittura per Cortex Tauri: `scripts/passaggio-dati.sh --esegui --abilita`
   Rifà il backup (uno nuovo, datato) e la verifica; se la verifica trova errori **non** accende nulla
   (uscita 3; `--accetta-avvisi` per accenderla lo stesso dopo aver letto il rapporto). Poi scrive
   `tauri-scrittura.json` nella cartella dati (Swift lo ignora). Da lì Cortex Tauri, al prossimo avvio,
   scrive sui dati veri: sempre **mai con l'app Swift aperta** (ricontrollata prima di ogni scrittura),
   mai con un'altra istanza.
6. (Facoltativo, separato) installazione affiancata: copiare il bundle in `~/Applications/Cortex
   Tauri.app` (`ditto "src-tauri/target/release/bundle/macos/Cortex Tauri.app" ~/Applications/"Cortex
   Tauri.app"`). L'app Swift resta dov'è. Al primo avvio macOS può chiedere l'ok in Privacy e sicurezza
   (firma ad hoc).
7. Le due app **non** vanno tenute aperte insieme: si usa l'una o l'altra (Tauri si mette da sola in sola
   lettura se vede Swift aperta).

Tornare indietro:

- spegnere la scrittura: Impostazioni › Dati › **Spegni la scrittura** (sola lettura subito), oppure
  `scripts/passaggio-dati.sh --esegui --disabilita` con l'app chiusa;
- rimettere i dati com'erano al backup: `scripts/passaggio-dati.sh --esegui --ripristina
  ~/Library/Application\ Support/Cortex-backup-tauri/Cortex-<data>` (prima senza `--esegui` per la
  prova). Controlla l'impronta del backup, sposta i dati di adesso in `Cortex.prima-del-ripristino-<data>`
  (mai cancellati), copia il backup e ricontrolla l'impronta. Il backup non ha il marcatore: Tauri torna
  in sola lettura.

Lo script, in breve: prova per default (scrive solo con `--esegui`); uscita 0 fatto, 1 condizioni non
rispettate (Swift o Tauri aperti, cartella mancante), 2 uso sbagliato, 3 verifica con errori (scrittura
non accesa), 4 backup che non coincide. Il binario per la verifica è quello del bundle Release (o
`--bin`). Il marcatore vale solo se il backup che indica esiste ancora, fuori dalla cartella dati. Per
le prove, `PASSAGGIO_SOLO_TMP=1` rifiuta ogni cartella fuori da `/tmp` e `PASSAGGIO_PS_FILE` sostituisce
`ps` (così `smoke-t8.sh` simula l'app Swift aperta senza toccarla).

Provarlo a mano, sempre in `/tmp` (dopo `scripts/smoke-t8.sh` c'è un HOME finto con i dati di Swift):

```sh
export PASSAGGIO_SOLO_TMP=1 PASSAGGIO_PS_FILE=/dev/null   # /dev/null = nessuna app aperta
H=/tmp/cortex-tauri-t8-home
scripts/passaggio-dati.sh --dati "$H/Library/Application Support/Cortex" --backup-in /tmp/cortex-tauri-t8-backup
scripts/passaggio-dati.sh --dati "$H/Library/Application Support/Cortex" --backup-in /tmp/cortex-tauri-t8-backup --esegui --abilita --accetta-avvisi
HOME=$H CORTEX_AGENTS_PATH=/usr/bin:/bin src-tauri/target/debug/cortex-tauri   # senza CORTEX_DATA_DIR: «reale» del HOME finto, in scrittura
```

Impostazioni › Dati mostra «Scrivi sui dati reali» acceso, con il backup; **Spegni la scrittura** →
banner di sola lettura.

## Dati

- Cartella: `CORTEX_DATA_DIR` (con `~` espanso, percorso normalizzato; se manca si crea), altrimenti
  `$HOME/Library/Application Support/Cortex` (letto da `$HOME`, mai `appDataDir()`). Una
  `CORTEX_DATA_DIR` che punta alla cartella reale o dentro di essa (anche via symlink, e anche quella
  della home di sistema quando `$HOME` è finto) **non** conta come isolata: resta protetta.
- **La cartella reale è protetta**: senza `CORTEX_DATA_DIR` l'app è in sola lettura (banner),
  non crea né modifica alcun file. Si scrive solo con `CORTEX_DATA_DIR`, con
  `CORTEX_WRITE_REAL_DATA=1` o (T8) con il marcatore `tauri-scrittura.json` del passaggio
  (`{ backup, enabled, enabledAt, verifiedFiles, version: 1 }`, valido solo con `enabled` e un backup
  che esiste fuori dalla cartella), e mai se l'app Swift è aperta (`ps`, sola osservazione) o se un'altra
  istanza viva tiene `.instance.lock`. Con `CORTEX_WRITE_REAL_DATA=1` la cartella reale **non** si crea
  se manca (la crea l'app Swift): in quel caso sola lettura con motivo `notWritable`.
- `.instance.lock`: `{ "app": "tauri", "pid", "startedAt" }`, solo se scrivibile. L'istanza Tauri
  tiene un `flock` esclusivo sul file per tutta la vita: un'altra istanza Tauri viva → sola lettura
  (`otherInstance`), anche se partono insieme; un lock Tauri senza flock è di un'istanza morta e si
  sostituisce (anche se il suo pid è stato riusato). Per un lock di chi non usa `flock` (`app` diverso
  da `tauri`, cioè Swift quando lo scriverà) conta il pid (`kill(pid, 0)`): vivo → sola lettura, morto
  → si sostituisce. Si toglie all'uscita (`RunEvent::Exit`, quindi anche chiudendo la finestra), solo se
  è ancora nostro.
- `projects.json`: formato Swift (`{ projects: [{ dateAdded, id, name, rootPath, themeID? }], version }`).
  UUID e date ISO 8601 (senza frazioni di secondo) validati come farebbe `JSONDecoder`. File illeggibile
  → avviso (che resta per la sessione); spostato in `projects.corrupt-<unix>.json` (`-1`, `-2`… se il
  nome c'è già) **solo se** scrivibile, altrimenti lasciato dov'è.
- `tauri-settings.json` (solo Tauri): `{ version: 1, themeId, variant, sidebar2Collapsed, lastLocation }`,
  con `lastLocation = { kind: "project", id }` o `null`. In sola lettura le modifiche restano in memoria
  e il banner lo dice una volta.
- Scritture: JSON come `JSONEncoder` Swift, file temporaneo + `rename` (`src-tauri/src/json_io.rs`).
  **Verificato in T1 contro un `JSONEncoder` vero** (Swift 6.4, i modelli Swift dell'app compilati in
  `/tmp` con un generatore, copia in `src-tauri/tests/fixtures/swift/genera.swift`): chiavi ordinate
  per byte, `" : "`, rientro di 2 spazi, **nessun a capo finale**, array e oggetti vuoti come
  `[\n\n  ]` / `{\n\n  }`, caratteri di controllo come Swift. `projects.json` scrive `/` come `\/`
  (`ProjectStore` non usa `.withoutEscapingSlashes`); chat, indice e `chat-permissions.json` no. Le
  uscite Swift sono fixture (`tests/fixtures/swift/`) e `tests/chat_format.rs` confronta byte per byte.
- **Ogni scrittura passa da `gate.rs`** (`WriteGate::check`): in sola lettura non si scrive; sulla
  cartella reale (solo con `CORTEX_WRITE_REAL_DATA=1`) l'app Swift si ricontrolla **prima di ogni
  scrittura** e, se è aperta, la scrittura non avviene, la cartella passa in sola lettura per il resto
  della sessione e l'evento `readonly-changed` accende il banner. Sulla cartella isolata l'app Swift
  lavora altrove e non conta (come in T0).
- Chat (formato Swift, `ConversationArchive`): `conversations/<projectID>/<chatID>.json`
  (`{ conversation, version }`, date al secondo), `conversations/<projectID>/index.json` (date al
  millisecondo, come `indexEncoder`), migrazione una volta dal file unico `conversations/<projectID>.json`
  con backup `<projectID>.pre-v11-<stamp>.bak.json`; file corrotto o di versione più recente → messo
  da parte (solo se scrivibile) e le altre chat restano; indice mancante o rotto → ricostruito.
  Testo in streaming salvato al massimo ogni 2 s; all'apertura un messaggio `streaming` diventa
  `interrupted` con l'avviso «Cortex si è chiuso…».
- `chat-permissions.json`: regole predefinite per progetto (valgono per le chat **nuove**).
- `sessions.json` (T2, formato Swift `WorktreeSession`, `/` scritto `\/` come `SessionStore`):
  scritto dalle Sessioni; v1 senza turni si legge (turno sintetizzato dal prompt); una Sessione
  `running` con agente al riavvio diventa `interrupted`. File illeggibile → `sessions.corrupt-<unix>.json`;
  di versione più recente → non caricato, **mai sovrascritto** (le Sessioni restano in sola lettura e
  non se ne avviano). Log dell'agente in `logs/<sessionID>.log`.
- `terminals/<projectID>.json` (formato `TerminalStore`, senza scrollback, ordinati per
  `createdAt, id`), `terminal-settings.json`, `agents.json` (con la migrazione dal formato vecchio e
  il backup dei file rotti, come Swift): scritti senza `\/` (`.withoutEscapingSlashes`).
- **Verifica nei due sensi** (criterio 3): `src-tauri/tests/fixtures/swift/genera-t2.swift` (i
  modelli Swift dell'app compilati in `/tmp`, istruzioni in testa al file) ha scritto le fixture di
  `tests/fixtures/swift/t2/`; `tests/t2_format.rs` le decodifica e le riscrive byte per byte. Il test
  `files_for_the_reverse_check_with_swift` scrive i file di Tauri in `$CORTEX_T2_SWIFT_CHECK` (in
  `/tmp`), e il generatore Swift li rilegge tutti con i suoi decoder.
- `attentions.json` (T3): `{ items: [Attention], version: 1 }`, JSON come Swift, scritto da
  `attentions.rs`. Una sola Attenzione per sorgente (`source = { type, id }`): se si ripresenta si
  aggiorna, se era risolta si riapre. Le risolte restano 7 giorni, le `info` 24 ore. File di versione più
  recente → non caricato e **mai sovrascritto** (avviso); file rotto → `attentions.corrupt-<unix>.json`
  solo se scrivibile. In sola lettura restano in memoria. «In esecuzione ora» non ha file: è in memoria
  (`running.rs`), si svuota a ogni avvio.
- Impostazioni della chat: in `agents.json` sotto la chiave `chat`, come `ChatSettings` Swift
  (`defaultMode`, `inactivityTimeout` 30…3600): Tauri modifica solo quelle due chiavi, lascia il resto.
  L'archiviazione automatica (giorni, 0 = mai, predefinito 4) non esiste in Swift: è
  `chatAutoArchiveDays` in `tauri-settings.json`.
- Temi importati: `Themes/<id>.json`, copia byte per byte del file scelto, solo dopo la validazione.
- **File dei progetti (T4).** Cortex scrive solo le note (`.md`) aperte e modificate, le note nuove e
  le rinomine, sempre attraverso `WriteGate` (in sola lettura nessun file del progetto si tocca). Come
  `NoteFileService` Swift: scrittura atomica (`.cortex-tmp-<uuid>` nella stessa cartella, permessi
  dell'originale, `rename`), codifica (UTF-8, Windows-1252, Latin-1), BOM e a capo (LF, CRLF, CR,
  misti) dell'originale; un testo non rappresentabile nella codifica originale passa a UTF-8. Prima di
  scrivere si confronta l'impronta SHA-256 del disco con quella dell'ultima lettura: diversa →
  conflitto, nessuna scrittura; uguale al testo → nessuna scrittura (né mtime toccato). Un file
  sparito non si ricrea da solo. Nessun percorso fuori dalla cartella del progetto (`..`, assoluti,
  symlink che escono). Limiti della scansione come Swift: 5.000 note, metadati dai primi 16 KB, niente
  metadati oltre 2 MB; oltre 2 MB di testo l'anteprima è «troppo grande» (`tooLarge`).
- **Bot (T5)**, solo Tauri (Swift non ha i bot): `bots/<slug>/` con `bot.json` (JSON come Swift:
  `version`, `id` UUID, `name`, `role`, `symbol`, `color`, `group`, `agent { provider, model }`,
  `permissionMode` `ask|acceptEdits|approveForMe|fullAccess`, `enabledProjects`, `triggers { chat,
  schedules: [{ id, cron, prompt, enabled }] }`, `allowedHandoffTo`, `createdAt`, `pinned`, `paused`,
  `archived`, `memoryMode` `propose|auto`, `disturb` `all|urgent|digest`, `dailyBudget { runs }`,
  `themeId?`), `SOUL.md` (con la sezione «## Regole dalla chat»), `MEMORY.md`, `istruzioni/*.md` (entrano
  nel prompt), `registro/<AAAA-MM-GG>-<runId>.md` (un file per giro: richiesta, risposta, esito,
  strumenti `cortex_*` chiamati), `chats/` (stesso formato delle chat dei progetti, `index.json` e un
  file per chat), `.history/SOUL/<n>.md` (ogni versione precedente; `proposta.json` per la regola in
  attesa), `proposte.json` (proposte del bot con stato ed esito), `memoria-in-attesa.json` (voci in
  attesa e ultime scritte da sole, per Annulla), `.stato.json` (ultimo giro, ultimo scatto di ogni
  orario, giri per giorno, Sessioni lanciate dal bot). Slug dal nome (`-2`, `-3`… se c'è già); un
  `bot.json` illeggibile va nel backup accanto (come gli altri JSON) e gli altri bot restano.
  `bots/impostazioni.json`: «Pausa bot» (ferma orari, compiti ed esiti di tutti i bot; «Esegui ora» e chat restano). `project-settings.json`: per progetto
  `maxConcurrentBots` (1…10, predefinito 2). `tasks/<id>.json`: compiti tra bot (`from`, `to`,
  `title`, `body`, `projectID?`, `parentTaskID?`, `depth`, `status`
  `queued|running|waitingUser|done|failed|cancelled`, `result`, `links`). `.run/` (0700): socket e
  configurazione MCP di un turno (file 0600), tolti a fine turno.
- `tauri-settings.json` ha due chiavi in più: `terminalRenderer` (`webgl` | `dom`, l'interruttore di
  Impostazioni › Terminale) e `claudeRenderer` (`auto` | `classic` | `fullscreen`, spec bot §12).
- **T10a, chiavi nuove, tutte facoltative** (senza, i file si leggono e si riscrivono come prima; un
  valore illeggibile vale «assente»): `TerminalRecord.chatID` (UUID maiuscolo) e `stopReason`
  (`idle | limit | user | exited`); `Conversation.terminalSpans` (`[{ terminalID, startedAt, endedAt? }]`,
  ISO 8601) e `Message.via` (`"terminal"`); `terminal-settings.json` `agentIdleMinutes` (0 = mai, 5–240)
  e `maxLiveAgents` (1–20), scritte **solo se diverse dal predefinito** (30 e 6), così il file di Swift
  resta identico. **Se l'app Swift riscrive uno di questi file, le chiavi nuove si perdono senza errore**
  (tornano i predefiniti, i tratti spariscono, il legame chat ↔ terminale si scioglie): accettato. Swift
  le decodifica (le ignora): provato con gli store Swift veri nello smoke T8, passo 9.
- `hooks/` (T10a): `cortex-hook` (0755) e un `<TERMINALID>.json` (`--settings`) per terminale Claude
  vivo; `terminal-turns/<TERMINALID>.jsonl`: le righe degli hook. I due file del terminale si tolgono a
  tratto chiuso.

## IPC

T0: `boot_info`, `list_projects`, `set_settings`, `smoke_report`. T1: i comandi della spec
(`add_project`, `remove_project`, `rename_project`, `set_project_theme`, `list_chats`, `load_chat`,
`create_chat`, `rename_chat`, `archive_chat`, `unarchive_chat`, `duplicate_chat`, `set_chat_mode`,
`set_chat_workspace`, `send_message`, `stop_turn`, `allow_denied`, `restart_with_summary`,
`lock_status`) più quelli elencati negli scostamenti. Eventi: `projects-changed`,
`chats-changed { projectId }`, `lock-changed { path, owner }`, `readonly-changed` (DataDirInfo).
Gli eventi di un turno viaggiano su un `Channel<ChatEvent>` per turno, in ordine.

Tipi Rust con `serde(rename_all = "camelCase")`, specchio TS in `src/ipc/types.ts` con validatori; gli
esempi in `ipc-samples/` (T1: `chat-events.json`, `chat-index.json`, `conversation.json`,
`error-conflict.json`, generati da un turno vero con il Claude finto) sono letti da
`src-tauri/tests/ipc_samples.rs` (andata e ritorno identica) e da `src/test/ipc.test.ts`. Le chat
viaggiano con le chiavi dei file Swift (`projectID`, `claudeSessionID`, …): un solo formato.
Errori: `{ kind, message }` in italiano; `kind` in più da T1: `notFound`, `conflict`. Da T2 `conflict`
vuol dire solo «cartella già in scrittura, avviare comunque?»; agente mancante, cartella sparita o
terminale già vivo sono `notAvailable`.

T2: `list_agents`, `detect_agents(force)`, `list_terminals`, `open_terminal`, `reopen_terminal`,
`write_terminal`, `resize_terminal`, `close_terminal`, `terminal_settings`, `set_terminal_settings`,
`list_sessions`, `start_session`, `attach_session_log`, `session_diff`, `approve_session`,
`discard_session`, `stop_session`. Eventi: `terminal-activity { id, kind }`, `terminals-changed
{ projectId }`, `sessions-changed`, `lock-changed`. I byte del PTY viaggiano su un
`Channel<InvokeResponseBody::Raw>` (in JS un `ArrayBuffer`, niente JSON), accorpati ~8 ms e mai
tagliati a metà di un carattere UTF-8. Campioni in `ipc-samples/` (`terminals-load.json`,
`terminal-settings.json`, `agent-infos.json`, `sessions-load.json`, `session-diff.json`,
`session-log-events.json`, `approve-result.json`), generati dai tipi Rust.

T3: `list_attentions`, `resolve_attention(id, action)`, `list_running`, `stop_running(id)`,
`get_app_settings`, `set_app_settings(patch)` (patch con `app`, `chat`, `terminal`, `agent`,
`resetAgent`), `import_theme(path)`, più `set_focus`, `list_themes` e gli smoke (vedi scostamenti).
Eventi `attentions-changed` e `running-changed` (senza dati: la UI rilegge). Campioni
`attentions-load.json`, `running.json`, `app-settings.json`, `settings-full-patch.json`; `boot-info.json`
ha ora i `tokens` del tema personalizzato e `chatAutoArchiveDays`. Gli agenti viaggiano con i soli
**nomi** delle variabili d'ambiente, mai i valori.

T4: `scan_files`, `read_file`, `file_status`, `write_note(projectId, path, text, expectedHash,
format)`, `rename_path(projectId, path, newName)`, `create_note(projectId, dir, templateId, title,
body)`, `quick_open(projectId, query, limit)`, più gli smoke `smoke_files_write`,
`smoke_files_contains`, `smoke_files_report` (solo debug). Evento `files-changed { projectId, paths,
moved: [{ from, to }], rescan }` (osservatore `notify` + `notify-debouncer-full`, FSEvents, 50 ms di
raccolta). Campioni generati dai tipi Rust su un progetto vero in `/tmp`: `files-tree.json`,
`file-contents.json`, `write-outcomes.json`, `files-changed.json`, `quick-open.json`,
`file-status.json`.

T5: `list_bots`, `get_bot`, `bot_templates`, `bot_draft_from_words(text)`, `bot_capabilities`,
`create_bot(draft)`, `update_bot(id, config)` (→ `{ bot, notice }`: la modalità si abbassa se la
piattaforma non la regge, e lo dice), `bot_raw`, `write_bot_raw`, `set_bot_flags(id, pinned?, paused?,
archived?)`, `duplicate_bot`, `delete_bot` (→ dove è finita la cartella), `set_bot_enabled(botId,
projectId, enabled)`, `set_bots_paused`, `run_bot_now(id, prompt?)` (→ `started | queued | alreadyQueued`),
`stop_bot`, `bot_logs`, `soul_history`, `soul_version`, `restore_soul`, `soul_proposal`,
`apply_soul_proposal`, `discard_soul_proposal`, `bot_memory`, `write_bot_memory`, `approve_memory(id,
entryId?)`, `reject_memory`, `undo_memory`, `bot_tasks`, `assign_task`, `bot_proposals`,
`project_bot_queue`, `set_project_max_bots`, più `smoke_bot_report` (solo debug). Il bot è un «posto»
`bot:<UUID>`: i comandi di chat e file (T1, T4) accettano quell'id e lavorano nella cartella del bot
(`list_chats("bot:…")`, `scan_files("bot:…")`, …); salvare `SOUL.md` dalla scheda File ne mette in
cronologia la versione di prima. Eventi: `bots-changed` (la UI rilegge), `chats-changed { projectId:
"bot:…" }`. Attention: tipo in più `botFailed`, campo facoltativo `quiet` (vedi Attenzioni).
Campioni generati dai tipi Rust: `bots-load.json`, `bot-templates.json`, `bot-capabilities.json`,
`bot-memory.json`, `soul-history.json`, `soul-proposal.json`, `bot-tasks.json`, `bot-outcomes.json`,
`project-queue.json`, `attentions-bots.json`. Il campione degli esiti ha trovato un `run_id` non in
camelCase negli enum con campi (ora `rename_all_fields`).

T6: `scan_agentic(projectId) -> AgenticMap`, `read_agent(projectId, path) -> AgentDetail` (frontmatter,
file grezzo con impronta, memorie, provenienza, Usato da, Giri recenti), `write_agent(projectId, path,
text, expectedHash) -> WriteOutcome` (`conflict` se il disco è cambiato: niente scritto),
`list_marketplaces(projectId) -> MarketplacesView`, `plugin_action(projectId, pluginId, action,
expectedHash?) -> { status: done | conflict, message, settingsHash }`, `probe_mcp(projectId, serverId)
-> McpProbe`, più `smoke_agentic_report` (solo debug). Tutti accettano anche `bot:<UUID>` (tranne
`plugin_action`). Evento `agentic-changed { projectId }` dall'osservatore di T4 quando cambia un file
agentico (`.claude/`, `.mcp.json`, `CLAUDE.md`, …); i salvataggi di Cortex stesso (file temporanei) non
contano. Campioni generati dai tipi Rust su fixture `/tmp`: `agentic-map.json`, `agent-detail.json`,
`marketplaces.json`, `mcp-probes.json`, `plugin-actions.json`. Il registro «in esecuzione» di T3 ora
tiene anche gli ultimi 200 giri finiti (`recent()`, in memoria), per «Giri recenti».

T7: `list_pipelines(projectId) -> PipelineSummary[]`, `load_pipeline(projectId, pipelineId) ->
PipelineView` (pipeline, impronta, problemi, spec, domande, giri, giro attuale, agenti della cartella),
`load_run(projectId, pipelineId, runId) -> RunView`, `save_pipeline(projectId, pipeline,
expectedHash?, spec?, questions?) -> SaveOutcome` (`saved | conflict | invalid`: sempre validata, niente
scritto se non lo è o se il file è cambiato), `validate_pipeline(projectId, pipeline, questions?) ->
Issue[]`, `start_run(projectId, pipelineId, expectedHash?, onEvent: Channel<RunView>) -> RunView`
(`conflict` se `pipeline.json` non è più quello che hai visto e confermato), `stop_run(runId)`,
`gate_decision(runId, gateId, approve | reject, note?)`, `answer_question(projectId, pipelineId,
questionId, answer?)` (assente = Tieni il default), `verify_notary(projectId, pipelineId, runId) ->
NotaryCheck`, `infer_pipeline(projectId, onProgress: Channel<InferProgress>) -> Proposal`, più
`smoke_pipeline_report` (solo debug). I luoghi `bot:` sono rifiutati (le pipeline stanno nei
progetti). Evento `pipelines-changed { projectId, pipelineId, runId }` a ogni cambio di un giro.
`Starter` ha in più `{ type: "pipeline", id }` (i giri dei bot avviati da un passo). Attenzione
`pipelineGate` con sorgente `{ type: "pipeline", id: "<runId>:<gateId>" }`, azioni Approve/Reject/Open;
voce di «In esecuzione» `kind: "pipeline"`, `sourceId` = id del giro. Campioni generati dai tipi Rust:
`pipelines-list.json`, `pipeline-view.json`, `run-view.json` (catena del notaio vera, ricontrollata nei
test), `notary-check.json`, `proposal.json`, `infer-progress.json`, `save-outcomes.json`.

T8: `real_data_status() -> RealDataStatus { isolated, source: env | passaggio | null, marker, backupExists,
enableCommand }` e `disable_real_data_writing() -> RealDataStatus` (`notAvailable` sulla cartella isolata,
con `CORTEX_WRITE_REAL_DATA=1` o se è già spenta; dopo, `readonly-changed`). Campione
`real-data-status.json`.

T10a: `continue_in_terminal(projectId, chatId, cols, rows, force?, onData: Channel<Bytes>) ->
TerminalInfo`, `return_to_chat(chatId)`, `claude_session_owner(claudeSessionId) -> SessionOwner | null`
(`{ kind: chat | terminal, id, title, chatId? }`), `create_workspace_session(projectId, title) ->
SessionView`, `folder_check(projectId, workspace?) -> FolderCheck { path, owner, repository, dirtyFiles }`
(per le conferme), `chat_to_new_session(projectId, chatId) -> ChatSummary` («Usa una nuova sessione»:
la chat stessa o la sua copia con il riassunto, secondo il passo zero), più
`smoke_chat_terminal_report` (solo debug). Eventi `session-owner-changed { claudeSessionId, owner }` e
`agent-paused { terminalId, projectId, title, reason, idleMinutes }`. `ChatSummary.liveTerminalId?`,
`TerminalRecord.chatId?`/`stopReason?`, `Conversation.terminalSpans?`, `Message.via?`. Errori nuovi
`sessionBusy` e `agentLimit`. Campioni: `session-owner.json`, `folder-check.json`, `agent-paused.json`,
`error-session-busy.json`, `error-agent-limit.json`, più le chiavi nuove in `conversation.json`,
`chat-index.json`, `terminals-load.json`, `terminal-settings.json`.

## Pipeline (T7)

- **File.** `.cortex/pipelines/<id>/pipeline.json` (`version`, `id`, `name`, `goal`, `trigger`,
  `nodes`, `edges`, `budget`), `spec.md`, `questions.md` (`## q1 · testo` poi `- blocca:`, `- default:`,
  `- risposta:`, `- risposta il:`; si riscrive conservando il resto). I giri in `runs/<YYYYMMDD-HHMMSS-xxxx>/`:
  `run.json`, `notary.jsonl`, `consegne/<nodo>.md`, `<cancello>.log` per i COMMAND. Consiglio: `runs/` nel
  `.gitignore` del progetto (Cortex non lo tocca).
- **Validazione** (in Rust, per salvare, avviare e accettare): id validi e unici, frecce tra nodi che
  esistono, consegne senza giri (le sfide sì, all'indietro), sfide solo tra passi, cancelli con
  proprietario (HITL/HOTL di una persona, COMMAND con un comando e solo lì), agenti e bot che esistono,
  domande che bloccano nodi veri.
- **Esecuzione.** Un thread per passo o comando; un giro alla volta per pipeline. Passo di agente:
  `claude -p` in stream-json con `--append-system-prompt` = corpo del `.md` dell'agente + regole del
  passo, `--setting-sources user`, `--tools Read,Glob,Grep` e `--permission-mode default`; con `access:
  edit` anche `Edit,Write` e `acceptEdits`; `--disallowedTools` col resto di `Bash Edit Write MultiEdit
  NotebookEdit WebFetch WebSearch`. Il prompt: obiettivo, ruolo, controlli IN/ON, spec.md, domande
  risposte, consegne di chi viene prima, esiti dei cancelli. Passo di bot: un giro del `BotRunner` con
  `Trigger::Pipeline` (coda, budget e modalità del bot). COMMAND: `/bin/sh -c` nella cartella di lavoro
  (avviato e fermato come i turni di T1), tempo massimo (`timeout`, predefinito 600 s), uscita in un log.
- **Worktree.** Una pipeline con passi `edit` lavora in un worktree creato come **Sessione** di T2 senza
  agente (`create_for_pipeline`): a fine giro la Sessione va «in attesa» (Attenzione sessionReady: diff,
  Approva, Scarta come sempre) o «interrotta». Serve un repo git; senza passi `edit` si lavora nella
  cartella del progetto.
- **Comandi in una pipeline che scrive.** Un passo `edit` può cambiare qualunque file del worktree (che è
  uno solo per giro, su tutti i rami), anche lo script di un cancello COMMAND: sarebbe Bash dalla porta
  di servizio. Perciò in una pipeline con passi `edit` **ogni COMMAND aspetta il tuo sì** (Attenzione
  urgente, «Approva ed esegui» dopo aver visto il diff della Sessione), e il sì si rifiuta finché un
  passo `edit` sta ancora lavorando. Se un passo `edit` finisce dopo la richiesta, il sì successivo si
  rifiuta una volta («riguarda il diff e approva di nuovo», voce nel notaio) e il seguente vale per i
  file di adesso; mentre il comando approvato gira, nessun passo `edit` parte nello
  stesso worktree (aspetta che finisca). Respingi ferma il giro senza eseguire niente. Il sì fa solo partire
  il comando: passa comunque se esce 0. Lo stesso vale con passi affidati a **bot**: lavorano coi permessi
  loro, che possono comprendere i file del progetto. Senza passi `edit` e senza bot il comando parte da
  solo (gira su file che nessuno può aver toccato).
- **Permessi dei turni.** `--allowedTools` dà i permessi solo dentro la cartella di lavoro del passo:
  `Read(./**)`, e per i passi `edit` anche `Edit(./**) Write(./**)`; Glob e Grep restano disponibili
  ma senza permesso preso, e fuori dalla cartella chiederebbero un sì che in `-p` nessuno dà. Nessun
  server MCP: `--mcp-config '{"mcpServers":{}}' --strict-mcp-config`, come i bot.
- **`.git` del worktree.** I passi hanno il divieto `Edit/Write(./.git)` e `(./.git/**)`; in più, dopo
  ogni passo che scrive, Cortex confronta il file `.git` del worktree con quello dell'avvio: se è
  cambiato (un gitdir scelto dall'agente porterebbe i comandi git della Sessione su una config sua) lo
  rimette com'era e il passo fallisce, quindi il giro si ferma. Lo stesso controllo c'è a fine passo anche
  se il giro è già fermo, e a fine giro prima di passare il worktree alla Sessione (che allora va
  «interrotta», non «in attesa»). Anche un `.git` più giù (maiuscole comprese: macOS non le distingue)
  viene tolto e fa fallire il passo. Tutti i comandi git di Cortex girano con `-c core.fsmonitor=false` e, prima di
  partire, rifiutano un `.git` che è un link o un file `gitdir:` che porta dentro la cartella stessa o fuori
  da un `.git/worktrees/…` (o `.git/modules/…`)
  (così anche un diff aperto mentre il passo scrive non segue un gitdir fatto dall'agente).
- **Link che portano fuori.** Prima del primo passo, se il worktree ha un link simbolico che porta fuori
  (o non si risolve), il giro non parte e la Sessione si chiude: Edit/Write ci passerebbero attraverso.
- **Ancora del notaio.** Dopo ogni voce Cortex scrive `{seq, hash}` dell'ultima in
  `<dati>/pipeline-anchors/<runId>.json`, fuori dal repo. Verifica (e la vista del giro) confronta la
  fine del registro con l'ancora: un taglio delle ultime voci o una riscrittura con gli hash ricalcolati
  si vedono. Senza ancora (giro fatto altrove) la catena può tornare, ma lo si dice.
- **Timeout dei cancelli** al massimo 7 giorni: oltre, la pipeline non è valida (e il motore lo limita
  comunque).
- **Bot nei passi.** Solo bot abilitati sul progetto e non archiviati: controllato alla validazione
  (salva, avvia, Accetta) e di nuovo al momento del turno.
- **Link simbolici.** Se `.cortex`, `.cortex/pipelines`, la cartella della pipeline, `runs/`,
  `pipeline.json`, `spec.md` o `questions.md` sono link (un repo clonato può portarli), Cortex non li
  segue: la pipeline non compare, non si salva né si avvia (`conflict` con il percorso). I giri che sono
  link non si leggono né si riscrivono.
- **Avvio di ciò che hai visto.** Avvia manda l'impronta di `pipeline.json` della pagina (e della
  conferma dei comandi); il motore legge il file una volta sola e, se l'impronta è cambiata, rifiuta.
- **Cancelli.** HITL: aspetta te (Attenzione urgente). HOTL: Attenzione non urgente, passa al timeout
  (predefinito 30 min) con l'orologio iniettabile e un solo timer (al massimo 15 min di sonno). COMMAND:
  passa se esce 0, altrimenti è respinto. Un no ferma il giro. `control: ON`: chi viene dopo non aspetta.
- **Domande.** Una domanda aperta blocca il suo nodo; «Tieni il default» o una risposta la chiudono in
  `questions.md`, sbloccano il giro e finiscono nel notaio e nei prompt.
- **Notaio.** Voci `giro`, `passo`, `cancello`, `sfida`, `domanda`, `dove`; `hash` = SHA-256 di
  `prevHash` + corpo canonico, `prevHash` della prima = 64 zeri. `verify` segnala la prima voce
  illeggibile, tolta (`seq` che salta), alterata o che non si aggancia. Scritto in append con `sync_data`.
- **Budget.** `maxSteps` (predefinito passi × 3) conta i turni, correzioni comprese; `maxMinutes`
  (predefinito 120). Oltre: il giro si ferma con la nota.
- **Riavvio.** Un giro rimasto `running` su disco senza motore vivo si legge `interrupted`.
- **«Leggi con l'AI».** Inventario dalla mappa di T6 (agenti della cartella, non di plugin) più i bot
  abilitati sul progetto; il turno (sola lettura, cartella del progetto) riceve inventario, istruzioni e
  pipeline esistenti, e risponde solo JSON `{pipeline, spec, questions, weaknesses, note}`. Cortex estrae
  il JSON (anche dentro un blocco ```), normalizza gli attori (maiuscole, nomi → id), **tiene gli id**
  esistenti (pipeline con lo stesso nome = aggiornamento; nodi dello stesso attore = stesso id;
  `renamed` dice cosa ha cambiato), valida e aggiunge le debolezze sue (nessuna sfida, nessun cancello HITL,
  agenti della cartella non usati, passi `edit` senza un COMMAND dopo, ogni comando da controllare,
  passi che nessuno riceve). Niente scritto fino ad Accetta.

## Bot (T5)

- **Turno.** `claude -p <prompt> --output-format stream-json --verbose --include-partial-messages
  [--session-id | --resume] --append-system-prompt <SOUL + MEMORY + istruzioni + stato di Cortex +
  regole> --permission-mode default --setting-sources user --mcp-config <file del turno>
  --strict-mcp-config --tools Read,Glob,Grep --allowedTools "Read Glob Grep mcp__cortex"
  --disallowedTools "Bash Edit Write MultiEdit NotebookEdit WebFetch WebSearch" [--add-dir <radice di
  ogni progetto abilitato>] [--model]`, cwd = cartella del bot. Il bot non scrive mai da sé: agisce
  solo con gli strumenti `cortex_*`, che Cortex esegue con i controlli. Le chat col bot usano lo stesso
  turno (con ripresa della sessione) attraverso il `ChatStore` dei bot.
- **Server `cortex_*`.** In-app (`bots/mcp.rs`), JSON-RPC 2.0 (`initialize` con 2025-06-18,
  2025-03-26, 2024-11-05; `ping`; `tools/list`; `tools/call`; notifiche senza risposta; metodo
  sconosciuto −32601; JSON rotto −32700). Claude lancia `cortex-tauri --cortex-mcp <socket>` (stesso
  eseguibile, `main.rs` lo riconosce prima di Tauri): copia stdio ↔ socket Unix del turno, con un
  gettone casuale in `CORTEX_MCP_TOKEN` controllato sulla prima riga. Socket e configurazione nascono
  per il turno in `<data>/.run/` (o in una cartella temporanea se il percorso supera il limite dei
  socket) e spariscono quando il turno finisce. Strumenti: `cortex_list_projects`,
  `cortex_project_status` (titoli e stati, anche dei non abilitati), `cortex_read_chat`,
  `cortex_read_session_diff`, `cortex_start_session`, `cortex_open_terminal`, `cortex_send_to_chat`,
  `cortex_merge_session`, `cortex_propose`, `cortex_handoff`, `cortex_task_reply`, `cortex_remember`.
- **Matrice modalità × azione** (`decide`, §6.2): stato dei progetti sempre; contenuti solo dei
  progetti abilitati; fuori dai progetti abilitati ogni altra azione è **rifiutata** (né azione né
  Attenzione). Chiedi → ogni azione è una proposta. Accetta modifiche → Sessioni, terminali nei
  worktree, chat che non scrivono nella cartella principale; il resto proposta. Approva per me → in più
  il merge delle Sessioni lanciate da lui. Accesso completo → tutto, nei progetti abilitati. Una chat
  con Bash acceso conta come «scrive nella principale» ovunque sia (Bash esce dal worktree), e così
  una chat nuova se i predefiniti chat del progetto hanno Bash acceso. Una proposta è un'Attenzione (Approva/Rifiuta/Apri): Approva esegue l'azione con i dati della
  proposta, solo se il progetto è ancora abilitato, e una volta sola (lo stato si segna prima di
  eseguire).
- **Piattaforme.** Tabella delle capacità (`bot_capabilities`): solo Claude Code gira; Codex, Qwen e
  Grok sono «da verificare» (non selezionabili, e un `bot.json` scritto a mano con quelle non parte:
  Attenzione `botFailed`). Le modalità che la piattaforma non regge sono disattivate.
- **Orari.** Cron a 5 campi (liste, intervalli, passi, nomi no; giorno del mese *o* della settimana
  come cron), ora locale. Un solo timer per tutti i bot: dorme fino alla prossima scadenza, al più
  15 minuti, e si sveglia quando la finestra torna in primo piano; un orario perso (app chiusa, Mac
  addormentato) parte **una volta**. Un orario nuovo, cambiato, riacceso, o un bot che esce dalla
  pausa ripartono «da adesso» (niente giri persi recuperati).
- **Budget e coda.** `dailyBudget.runs` giri automatici al giorno (orari, compiti, esiti, «Esegui
  ora»; le chat no): oltre, il giro non parte e c'è un'Attenzione. Un turno alla volta per bot; per
  ogni progetto abilitato al più `maxConcurrentBots` bot insieme; gli altri in coda, nell'ordine
  d'arrivo; lo stesso orario si accoda una volta sola. «Ferma» toglie anche i giri in coda.
- **Compiti.** `cortex_handoff` crea un compito per un altro bot (ammesso da `allowedHandoffTo`, mai verso un bot con una modalità più ampia della
  propria o abilitato su progetti che chi passa il compito non ha, su un progetto solo se abilitato
  per chi passa il compito, mai
  a sé stesso, al più 3 passaggi a catena dallo stesso compito originale: anche i giri «esito di un
  compito» ereditano la catena). Il destinatario fa un giro col compito; se finisce senza
  `cortex_task_reply`, il compito si chiude col testo del giro. Il mittente fa un giro con l'esito.
  Un compito che non può partire (bot in pausa, Claude assente, tolto dalla coda) si chiude e il
  mittente lo sa.
- **Memoria.** «Propone e approvo io» (predefinita): le voci aspettano in `memoria-in-attesa.json`
  con **una** Attenzione per bot («vuole ricordare N cose»), Approva/Scarta una per una nella pagina
  del bot o tutte dall'Attenzione. «Scrive da sola»: riga `- AAAA-MM-GG · testo` in MEMORY.md, Annulla
  toglie esattamente quella riga. Doppioni scartati. Oltre 20 KB: Attenzione che propone di compattare
  (Cortex non taglia mai).
- **SOUL.** Ogni salvataggio (dalla scheda File, dal ripristino, dall'applicazione di una regola)
  mette in `.history/SOUL/` la versione di prima; Ripristina non perde mai la versione attuale. «D'ora
  in poi …» (anche «d'ora in avanti», «da ora / da adesso / da oggi in poi», «d'ora innanzi») in un messaggio della chat del bot
  → proposta di regola con diff piccolo; Applica la aggiunge a «## Regole dalla chat».
- **Disturba.** `all`: le Attenzioni del bot contano nel badge. `urgent` e `digest`: le sue proposte e
  memorie sono `quiet` (in fondo, «Non disturbano», fuori dal badge); i guasti restano urgenti.
- **Elimina.** La cartella va nel Cestino (`$HOME/.Trash`, nome `<slug> (bot Cortex)`, con un numero
  se c'è già; nei test e negli smoke `CORTEX_TRASH_DIR` in `/tmp`); le sue Attenzioni si chiudono.
  Duplica: `<slug>-copia`, id nuovo, stesso SOUL e istruzioni, senza memoria, registro e chat.

## Mappa agentica (T6)

- **Confinamento.** Ogni lettura passa da `agentic::confined::Confined`: il percorso relativo non può
  uscire con `..`, ogni symlink si legge (`read_link`) e si risolve **in modo lessicale prima di
  seguirlo**; se porta fuori dalla cartella reale del progetto, il file non si apre e l'elenco della
  cartella lo scarta. Poi un secondo controllo su `canonicalize`. I test registrano ogni percorso
  aperto (`Confined::with_log`) e falliscono se ce n'è uno fuori (`no_access_outside_the_folder_links_included`:
  link a file, a cartella, a `~/.claude` finto, `..` nei marketplace, `.claude` intero che porta fuori).
- **Niente file utente globali**: di `~/.claude/` si legge **solo** la cache dei plugin
  (`~/.claude/plugins`, da T9, sotto); agenti dell'utente, `projects/`, settings e memorie mai. Gli
  agenti con `memory: user` mostrano una nota («memoria a livello utente: non la leggo») invece del
  contenuto. Plugin installati = `enabledPlugins` di `.claude/settings.json` (+ `settings.local.json`)
  del progetto; i contenuti si leggono dalla cartella nel repo o dalla cache dei plugin.

### Plugin installati (T9)

- **Origine ≠ luogo.** `origin` = `repo` (cartella del plugin nel progetto) o `marketplace` (installato da
  un marketplace: il nome sta nell'id `plugin@marketplace`); `location` = `local` (file su questo Mac,
  letti), `missing` (abilitato ma i file non ci sono: «non su questo Mac», mai «remoto»), `remote` (solo
  per ciò che gira fuori; nessun agente o plugin lo è oggi: i server MCP `http`/`sse` restano
  «Server remoto» nella loro riga). Badge: «nel repo», «da marketplace X · locale», «da marketplace X ·
  non su questo Mac». Il vecchio booleano `local` (= «nel repo») è sparito da `PluginRef`/`PluginInfo`;
  `MarketplaceInfo.local` è diventato `inRepo`.
- **Dove si cercano i file** di un plugin abilitato, in quest'ordine: la cartella dichiarata dal
  marketplace del progetto (`source` percorso nel repo); poi la cache di Claude Code:
  `installed_plugins.json` → `installPath` (formato v1 `{id: {…}}` e v2 `{id: [{…}]}`, prima le voci con
  `projectPath` = questo progetto), altrimenti `cache/<marketplace>/<plugin>/` (o la sua versione più
  alta, `1.10.0` > `1.9.0`). Formato della cache: quello che Claude Code usa oggi (`~/.claude/plugins/
  {installed_plugins.json,cache/…}`), **da verificare** su una nuova versione del CLI.
- **Confinamento**: `Places` = progetto + cache dei plugin, ciascuno un `Confined` (link e `..` che escono
  non si seguono: un `installPath` con `..`, un link nella cache verso `~/.claude/projects`, una cartella
  della cache che è un link fuori → plugin «non su questo Mac», niente letto). I percorsi dei file della
  cache si mostrano come `~/.claude/plugins/…`. Il test `scan_opens_only_project_and_plugin_cache`
  registra ogni percorso aperto e fallisce se uno sta fuori da progetto e cache o dentro `projects`.
- **Da dove**: `CORTEX_CLAUDE_PLUGINS_DIR` se impostata (assoluta, senza `..`, e deve chiamarsi
  `plugins`: non si allarga a `~/.claude` né alla HOME), altrimenti `$HOME/.claude/plugins`; in una prova
  `CORTEX_SMOKE` la cache si legge solo se sta in `/tmp` (le prove non toccano mai i plugin veri). I test
  passano sempre la cartella a mano (default: nessuna cache). Un percorso del progetto non comincia mai
  con il componente `~` (una cartella `~` nel repo che ricalca la cache non si legge al suo posto).
- **Agenti con lo stesso nome** (es. `code-reviewer` nel repo e in un plugin): la mappa li mostra tutti e
  due, con un avviso sul secondo; nei giri, nell'inventario di «Leggi con l'AI» e nei badge della lavagna
  vale il **primo** (il repo prima dei plugin, poi i plugin in ordine di id). Niente namespace
  `plugin:agente` per ora.
- **Prova MCP** dei server di un plugin installato: il server si rilegge dalla cache, e solo se sta nella
  mappa (la prova non avvia un id che la scansione non ha trovato). «Usato da» legge anche gli agenti
  della cache.
- **La cache non è osservata**: dopo un'installazione o un aggiornamento fatto con Claude Code, la mappa
  si aggiorna al prossimo «Rileggi» o cambio di file del progetto. Senza `installed_plugins.json`, fra
  più versioni nella cache vince la più alta (`1.10.0` > `1.9.0`) o, se non sono numeri (commit), la più
  recente. Un `installPath` fuori da `~/.claude/plugins` (marketplace «cartella locale») non si legge:
  il plugin risulta «non su questo Mac».
- **Pipeline**: `agent_definitions(root, plugins_dir)` prende tutti gli agenti locali della mappa (prima
  solo `plugin.is_none()`); il motore riceve la cache in `EngineConfig::plugins_dir`. Gli agenti dei
  plugin non si modificano da Cortex (si modificano nel plugin) e le loro memorie `project`/`local`
  restano quelle del progetto.
- **Limiti**: profondità 8, 100.000 voci, 256 KB per file letto; cartelle pesanti saltate
  (le stesse di T4: `.git`, `node_modules`, `target`, `.venv`, `.next`, `Pods`, …; e le cartelle nascoste
  fuori da quelle agentiche). Oltre i limiti: `truncated` e una riga nella mappa.
- **Lettori tolleranti**: frontmatter senza crate YAML (scalari, liste `[a, b]` e `- a`, virgolette);
  frontmatter rotto, JSON rotti, TOML di Codex letto riga per riga → **avviso** sul file, mai panico.
- **Segreti**: argomenti, URL e comandi degli hook con valori che sembrano chiavi mascherati (`•••`);
  per `env`/`headers` solo i nomi.
- **Codex e Gemini**: agenti in `.codex/agents`, `.gemini/agents` mostrati «da verificare» (formato non
  documentato con certezza); comandi di Qwen/Gemini (TOML) letti; MCP di Codex da `.codex/config.toml`
  (`[mcp_servers.x]`). Le memorie `project`/`local` sotto `.claude/agent-memory[-local]/<nome>/` seguono
  la convenzione di Claude Code che conosco: «da verificare» col CLI vero.
- **Prova MCP** (`probe_mcp`): solo su clic + conferma. Server stdio avviato nel proprio gruppo di
  processi, `initialize` → `notifications/initialized` → `tools/list`, 10 s di limite, poi SIGTERM e
  SIGKILL al gruppo; stderr buttato. Server remoti (http/sse): niente prova, nessuna rete.
- **Marketplace**: Installa/Rimuovi = accendere/spegnere la voce in `enabledPlugins` di
  `.claude/settings.json` del progetto, con conferma e controllo d'impronta (se il file è cambiato nel
  frattempo: `conflict`, niente scritto). Il file si riscrive conservando **il testo originale** delle
  altre chiavi (`serde_json` con la feature `raw_value`). Nessun download: Aggiorna è spento con il
  motivo (rete). Un `.claude` che è un link verso fuori fa rifiutare la scrittura.
- **Modifica di un agente**: solo file scansionati e non di plugin; scrittura atomica di T4 con
  `expectedHash` (stessa codifica/BOM/a capo). La bozza resta dopo un conflitto; «Mantieni la mia»
  chiede conferma e scrive sull'impronta attuale.
- **Usato da**: nome dell'agente (≥ 3 caratteri) come parola intera, o il suo percorso, in: chat del
  posto (titolo e file della chat, fino a 200 chat / 2 MB), bot abilitati sul progetto (ruolo,
  SOUL.md, `istruzioni/`), Sessioni (titolo, prompt, turni), pipeline, altri agenti. Tutto in Rust,
  fuori dal thread della UI.
- **Giri recenti**: giri in corso e finiti dal registro di T3 (chat e bot che citano l'agente), Sessioni
  che lo citano con il loro stato, file del registro dei bot (`- Inizio:`/`- Fine:`/`- Esito:`). Al
  massimo 30, i più nuovi prima. I giri finiti stanno in memoria: dopo un riavvio restano Sessioni e
  registro dei bot.

## Permessi: più stretti di Swift (T4)

Il **formato** di `chat-permissions.json` e dei permessi nelle chat è identico a Swift (stesse chiavi,
stessi valori). Cambia solo la semantica, più stretta. Differenze da portare anche nell'app Swift
(`ChatPermissions.swift`), una per una, con il test che la prova (`src-tauri/tests/permissions.rs`).

Chi applica davvero le regole è **Claude Code**: Cortex gli passa le regole valide con
`--allowedTools`. Il cancello di sicurezza è quindi **quali regole Cortex accetta** (`issue_bash`,
`issue_mcp`, punti 2–4); il confronto del punto 1 serve all'interfaccia (chiudere un riquadro di
rifiuto, dire «basta rimandare»).

1. **Copertura di un comando Bash** (`bash_rule_covers`, solo interfaccia). Swift: `command == prefisso ||
   command.hasPrefix(prefisso + " ")`, quindi `Bash(git status:*)` copriva `git status && rm -rf ~`.
   Tauri: il comando dev'essere **uno solo e semplice**: nessun `;`, `&`, `&&`, `|`, `||`, `$`, `$(`,
   backtick, `<`, `>`, `(`, `)`, `{`, `}`, `[`, `]`, `*`, `?`, `!`, `#`, `\`, a capo, nemmeno fra
   virgolette (test `concatenations_do_not_pass_behind_a_prefix`, `substitutions_do_not_pass`,
   `redirections_do_not_pass`, `subshells_groups_globs_and_comments_do_not_pass`); niente assegnazioni in
   testa (`FOO=1 git status`, `leading_assignments_do_not_pass`); confronto **a parole intere** dopo
   aver tolto le virgolette (`Bash(git log:*)` non copre `git logx`, `prefix_holds_on_whole_words`);
   una regola esatta copre solo quel comando (`an_exact_rule_covers_only_that_command`); dopo un
   prefisso non sono coperte le opzioni che eseguono comandi o scrivono file (`--config`, `--exec`,
   `--upload-pack`, `--output`, `--script-shell`, `--ext-diff`, `--textconv`, …,
   `options_that_run_commands_are_not_covered_by_the_prefix`); una regola non valida non copre nulla
   (`an_invalid_rule_covers_nothing`). Vale per «basta rimandare», per chiudere un riquadro di
   rifiuto e per `allows_bash` (`allows_bash_segue_le_regole_rigorose`).
2. **`:*` è un elenco di cose ammesse, non di divieti** (`issue_bash`). Swift accettava col prefisso
   tutto ciò che non era vietato: alias (`cargo t:*`, `npm rum:*`), toolchain (`cargo +nightly:*`),
   sottocomandi non elencati (`git rebase:*` con `--exec`, `npm init:*`, `brew ruby:*`, `gh ext:*`,
   `docker container:*`), e proponeva `Bash(cargo test:*)`, `Bash(npm test:*)`, `Bash(swift build:*)`
   (eseguono codice del progetto). Tauri, per i programmi con sottocomandi (`git`, `gh`, `npm`,
   `pnpm`, `yarn`, `cargo`, `docker`, `docker-compose`, `brew`, `go`, `uv`, `pip`, `poetry`, `swift`,
   `bun`, `deno`, `gem`, `bundle`, …), ammette `:*` **solo** per `git status` e `git blame`; tutto il
   resto solo come comando esatto, con un messaggio che dice perché
   (`prefixes_worth_full_bash_are_not_valid_rules`,
   `project_build_and_test_only_as_exact_command`,
   `build_and_test_proposals_are_exact_commands`, `narrow_rules_stay_valid`). Un
   interprete (`python3`, `bash`, `node`, `deno`, `npx`, `pnpx`, …) con `:*` solo se dopo c'è il
   percorso di uno script (`Bash(python3 scripts/x.py:*)`): `bash +x:*`, `deno eval:*`, `bun x:*`
   no. Programmi di build (`make`, `gnumake`, `cmake`, `just`, `gradle`, `xcodebuild`, …) e programmi
   che eseguono comandi con le loro opzioni (`rg --pre`, `fd -x`, `vim -c`, `sqlite3 .shell`, `lldb`,
   `gdb`, `man -P`, `zip -TT`, `busybox`, `gsed`, `less`) solo come comando esatto; `corepack` come
   `env`/`xargs` (mai). `sed`, `tee`, `ln`, `truncate`, `install` si aggiungono a quelli che modificano
   (solo esatti).
3. **Interpreti e lanciatori riconosciuti anche con la versione**: `python3.12`, `node20`, `pip3.11`
   sono `python`, `node`, `pip` (Swift: solo per nome esatto, e `Bash(python3.12:*)` passava). Elenco
   degli interpreti allargato (`pypy`, `julia`, `Rscript`, `irb`, `ts-node`, `tsx`, `powershell`, `mawk`…)
   (`interpreters_and_launchers_recognized_with_the_version_too`,
   `programs_that_edit_with_the_version`). Una regola che contiene un'opzione pericolosa non è
   valida.
4. **MCP confrontato esattamente server + strumento** (`mcp_rule_covers`). `mcp__srv__tool` copre solo
   quello strumento; `mcp__srv` (o `mcp__srv__*`) copre gli strumenti `mcp__srv__x`, mai
   `mcp__srv_bis__x` né `mcp__srv__altro__x`. Un nome con più di un `__` dopo il server è **ambiguo** e
   non è una regola valida (né un server di cui proporre le impostazioni); con «tutti i server» i
   server noti con nome ambiguo non si aggiungono a `--allowedTools` (`mcp_strumento_esatto`,
   `mcp_server_copre_solo_i_suoi_strumenti`, `mcp_ambiguous_names_are_not_valid_rules`,
   `mcp_server_of_a_tool_only_if_not_ambiguous`, `mcp_all_does_not_include_ambiguous_known_servers`).
5. **Server di plugin**: un `mcp__plugin_*` negato propone «carica le impostazioni del progetto» solo
   se `.claude/settings.json` o `settings.local.json` **del progetto** abilitano almeno un plugin
   (Swift: sempre, caricando hook e permessi del progetto senza motivo)
   (`plugin_server_proposes_project_settings_only_if_they_enable_it`,
   `disabled_plugins_do_not_count`). Le impostazioni dell'utente (`~/.claude`) non si leggono.
6. **Regole già salvate da Swift che ora non sono valide** (es. `Bash(cargo test:*)`,
   `Bash(python3.12:*)`, `mcp__a__b__c`) si scartano alla lettura, come Swift scarta quelle che per lui
   non sono valide: alla prossima scrittura spariscono dal file
   (`broad_rules_saved_by_swift_are_dropped_on_read`). Con l'app Swift corretta allo stesso
   modo non c'è differenza.
7. **Regole MCP ambigue per Claude Code non si passano**: `mcp__srv` (o `mcp__srv__*`) se fra i server
   noti ce n'è uno chiamato `srv__qualcosa`, e `mcp__srv__x` se `srv__x` è un server noto: Claude Code
   potrebbe leggerle come un altro server (`mcp_ambiguous_rules_with_known_servers_do_not_go_to_claude`).
   Come Claude Code divida davvero i nomi con più `__` non l'ho verificato sulla CLI: la regola si
   scarta per prudenza.

## Attenzioni e «In esecuzione ora»

- `hub.rs` è il punto d'incontro: le sorgenti (terminale, chat, Sessioni) chiamano `hub.terminal_waiting`,
  `chat_failed`, `session_ready`, `started`/`ended`… e non sanno nulla di file o eventi. Il hub sa anche
  che cosa è **a schermo** (`set_focus` dalla UI: terminale o chat correnti, solo con la finestra in
  primo piano e visibile): un terminale che suona mentre lo guardi, o una chat che fallisce mentre è
  aperta, non creano Attenzioni; tornare a schermo le risolve.
- Terminale (testi come `TerminalStore` Swift): campanella → `terminalBell`, 8 s di silenzio di un
  agente → `terminalSilence`; tornare all'output o chiudere risolve. Chat: errore del turno
  (`chatFailed`, urgente) o permesso negato (`chatDenied`, «Claude non ha potuto usare Bash (…)»); un
  nuovo turno risolve. Sessione: agente finito → `sessionReady` (azione Apri; Approva o Scarta
  risolvono), fallito → `sessionFailed` (urgente, ultima riga d'errore).
- «In esecuzione»: `RunningItem { id: "<kind>:<sourceId>", kind, sourceId, projectId, botId, title,
  startedBy, startedAt }`, `startedBy` = `user | chat | terminal | schedule | bot | agent` (gli ultimi
  per T5/T7). Ferma chiama lo stop della sorgente (Stop del turno, chiusura del terminale, Ferma
  l'agente della Sessione); la voce sparisce quando il processo finisce davvero.
- Il badge della barra 1 conta solo ciò che **disturba**: aperte e non `info` (con T5 anche i bot in
  riepilogo o silenziati andranno fra «Non disturbano»).

### Provare chat e terminale a mano (T10a)

Col Claude finto, dati e HOME in `/tmp` (il finto in modalità interattiva fa da TUI: prompt, eco delle
righe, `/exit`, `/crash`, `/permesso`; gli hook di `--settings` li lancia davvero):

```sh
R=/tmp/cortex-tauri-t10a-repo; rm -rf $R && mkdir -p $R && git -C $R init -q && echo ciao > $R/README.md \
  && git -C $R add . && git -C $R -c user.name=prova -c user.email=prova@local commit -qm inizio
mkdir -p /tmp/cortex-tauri-t10a-home
HOME=/tmp/cortex-tauri-t10a-home CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=/tmp/cortex-tauri-t10a-prova.log FAKE_CLAUDE_IDLE_MS=3000 \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t10a-prova src-tauri/target/debug/cortex-tauri
```

Aggiungi il progetto `/tmp/cortex-tauri-t10a-repo`. Prove: una chat, «ciao», poi **Continua nel
terminale** (piè o menu della chat): tab Terminale, nel log del finto `--resume <id>` e
`--permission-mode`; in Chat il riquadro «Aperta nel terminale» col compositore spento, in barra 2 l'icona
del terminale accanto alla chat. Scrivi una riga nel terminale, poi **Torna alla chat**: il segnaposto
«Nel terminale · hh:mm–hh:mm» e i due messaggi catturati; il turno dopo ha `-p --resume <stesso id>`.
**+ Nuovo terminale › Claude Code**, una riga: in barra 2 › Chat nasce una chat con quel titolo.
**Pausa**: Impostazioni › Terminale › «Pausa degli agenti fermi» a 5 min, un terminale Claude con una riga
e un altro tab a schermo: dopo 5 min «In pausa · inattivo» in barra 2 › Agenti › Terminali, con Riapri.
**Tetto**: «Agenti vivi al massimo» a 1, due terminali Claude: il primo va in pausa dopo 60 s di silenzio,
altrimenti `agentLimit`. **Cartella occupata**: chat in Modifica con un turno lungo
(`[scenario:slow]` nel prompt), intanto + Nuovo terminale › Claude Code: la conferma propone per prima
la nuova Sessione. In «In corso» la riga «Agenti vivi: n di m».

## Chat e terminale (T10a)

- **Sessione di Claude con un proprietario.** `claude_session/owner.rs`: registro in memoria, chiave il
  session-id in minuscolo. Un turno di chat prende la sessione quando parte (la guardia vive col turno),
  un terminale Claude quando parte il PTY (la guardia vive nel runtime e cade quando `waitid` vede
  l'uscita: fine, `/exit`, crash, SIGKILL). Chi trova la sessione presa riceve `sessionBusy` col
  proprietario («Turno in corso: aspetta che finisca o Ferma.» / «La sessione di Claude è già aperta nel
  terminale «…»»). Cambio di proprietario: evento `session-owner-changed { claudeSessionId, owner }`.
- **Coordinatore** `chat_terminal.rs` (`ChatTerminals`): «Continua nel terminale» (riusa il terminale
  legato fermo, altrimenti ne apre uno nuovo con `chatID`), «Torna alla chat» (chiusura gentile come T2,
  poi attesa che proprietario e tratto siano liberi, al massimo 5 s), tratti aperti e chiusi, turni
  catturati, chat nata da un terminale da zero (`claude_session_used` → `Conversation` con lo stesso
  `claudeSessionID` e `sessionStarted`). I record `ContinueLatest` (senza id) non si legano.
- **Hook** (`claude_session/hooks.rs`): un terminale Claude con un session-id parte con
  `--settings <data>/hooks/<TERMINALID>.json`. Il file dichiara `UserPromptSubmit`, `Stop`,
  `Notification` con matcher `idle_prompt` e con `permission_prompt`; ogni comando è
  `'<data>/hooks/cortex-hook' <tipo> '<data>/terminal-turns/<TERMINALID>.jsonl'` (quotato: la cartella
  dati può avere spazi), timeout 10 s. Il file è costruito come un oggetto JSON da `settings_value`:
  **T10b ci aggiunge `theme`** (`ClaudeSettings`, `write_claude_settings`) senza toccare gli hook. A tratto chiuso
  Cortex legge i turni (testo tuo e `last_assistant_message`, non strumenti né permessi), li accoda alla
  chat con `via: "terminal"` e toglie i due file del terminale. Il segnaposto del tratto resta e dice
  «testo dei turni, non i passaggi»; senza turni (hook spenti, `cortex-hook` che fallisce) dice che i
  turni si vedono riaprendo il terminale.
- **`cortex-hook`: uno script `sh` dentro il binario** (`hooks::SCRIPT`), scritto (0755, scrittura
  atomica) in `<data>/hooks/cortex-hook` al primo terminale Claude e riscritto solo se diverso. Perché
  non un secondo binario Rust: un eseguibile in più nel bundle va firmato, cercato nelle risorse (che in
  `tauri build --no-bundle` e in `cargo test` non ci sono) e tenuto allineato alla versione dell'app;
  lo script ha un solo sorgente, c'è in ogni build, e non fa niente che serva Rust (accoda una riga
  JSON con `printf`, `tr`, `sed`, `date`). Niente rete, ed **esce sempre con 0** anche senza argomenti,
  con stdin rotto o con il file impossibile da scrivere (test `cortex_hook_script_always_exits_zero`).
- **Pausa** (`terminal/store.rs`, `idle_tick`): un timer solo (thread `cortex-idle`, `recv_timeout`),
  svegliato da nuovi agenti, impostazioni e fuoco. Claude con hook: il conto parte dall'ultimo `Stop` /
  `idle_prompt` / `permission_prompt` (o dall'ultimo input, se dopo); tra `UserPromptSubmit` e `Stop`
  non va mai in pausa. Senza hook: dall'ultimo byte in uscita o input. «A schermo» è il `Focus` di T3
  (tab visibile in una finestra a fuoco): quello non va in pausa. La pausa è la chiusura di «Torna alla
  chat», con `stopReason` sul record; un'Attenzione aperta resta, col testo «Messo in pausa mentre
  aspettava te · Riapri…» (e che una richiesta di permesso può essersi persa).
- **Tetto** (`make_room`, prima di prendere lock e sessione): conta i terminali agente vivi (Claude,
  Codex, Qwen, Grok, Gemini, personalizzato), sceglie il più fermo fra i non visibili, senza output da
  60 s e non al lavoro secondo gli hook. Evento `agent-paused` per l'avviso nel riquadro.
- **Passo zero commutabile in un punto**: `src-tauri/src/claude_session/compat.rs` (costanti; i test
  passano un `Compat` diverso in `TerminalConfig`). Vedi sotto.

### Provare tema e segni a mano (T10b)

Shell con un `HOME` finto (il tuo `.zshrc` non si legge, e nessun file vero si tocca):

```sh
mkdir -p /tmp/cortex-tauri-t10b-prova/home /tmp/cortex-tauri-t10b-prova/progetti/alfa
echo 'export CORTEX_PROVA_ZSHRC=1' > /tmp/cortex-tauri-t10b-prova/home/.zshrc
HOME=/tmp/cortex-tauri-t10b-prova/home SHELL=/bin/zsh CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=/tmp/cortex-tauri-t10b-prova/finto.log \
  CORTEX_DATA_DIR=/tmp/cortex-tauri-t10b-prova/dati src-tauri/target/debug/cortex-tauri
```

Aggiungi il progetto `/tmp/cortex-tauri-t10b-prova/progetti/alfa`. **+ Nuovo terminale › Shell**:
`echo $CORTEX_PROVA_ZSHRC` stampa `1` (il tuo `.zshrc` è caricato), ogni comando ha una barretta
d'accento a sinistra, `false` la ha rossa; i link (`echo https://example.com`) hanno il colore
dell'accento. **⌘↑/⌘↓** saltano fra i comandi; **⌘F** con «Solo i miei» cerca solo nelle righe segnate.
Cambia tema e variante (Impostazioni › Aspetto, o il tema del progetto in barra 2): sfondo, cursore,
selezione, barra di scorrimento e 16 colori cambiano subito (`printf '\e[31mrosso \e[32mverde
\e[34mblu\e[0m\n'`). Impostazioni › Terminale › **Colori**: «Classici» = xterm puro, con l'anteprima;
«Segni sulle righe tue» spento vale per le shell nuove. **+ Nuovo terminale › Claude Code** (il finto):
ogni riga scritta torna come `❯ <riga>` con la barretta; nel log `$FAKE_CLAUDE_LOG.settings` c'è
`"theme": "light-ansi"` o `"dark-ansi"` secondo la variante, e nessun `theme` con «Claude usa i colori
del tema» spento. Con `FAKE_CLAUDE_NO_ECHO=1` le righe `❯` non arrivano e il ripiego si spegne dopo il
primo invio. Alla fine `ls -lA /tmp/cortex-tauri-t10b-prova/home`: solo il `.zshrc` (più l'eventuale
`.zsh_history`, che scrive `/etc/zshrc` di macOS uscendo, non Cortex).

## Terminale: tema e segni (T10b)

- **Palette** (`src/terminal/palette.ts`): per ogni look (Cortex, TeamSystem, SacredSpace) e variante
  una base dai colori di `themes.css` (rosso = errore, verde = successo, magenta = accento, grigi =
  inchiostri secondari; giallo, blu e ciano scelti sulla stessa tavolozza); `ansiFromBase` ne ricava i
  16 colori (i bright: più chiari sui temi scuri, più scuri sui chiari) e alza il contrasto fino a 4,5
  sullo sfondo (`ensureContrast`), tranne il nero o il bianco che coincide con lo sfondo. Un tema
  personalizzato usa i suoi colori (accento, superfici, inchiostro, successo, errore) e, per chiave, la
  sua mappa `terminal` (16 nomi di xterm: `black` … `brightWhite`, `"#RRGGBB"` o `{light, dark}`):
  vince sempre sulla corrispondenza. `themes.rs` la valida dopo i controlli di Swift (Swift la ignora).
  `xtermThemeOf` aggiunge cursore, selezione (accento al 30%), barra di scorrimento e righello. Il tema
  si legge dagli attributi `data-look`, `data-mode`, `data-theme` più vicini al terminale, quindi segue
  il tema del **progetto**, e si riapplica a ogni cambio. «Classici» = `CLASSIC_ANSI` (xterm) e
  `minimumContrastRatio` 1.
- **Tema di Claude** (`claude_session/theme.rs`): il frontend dice a Rust la variante effettiva, l'accento
  e lo sfondo (`set_terminal_appearance`, a ogni cambio di tema); un terminale Claude nuovo con
  l'interruttore acceso riceve `theme` nel file `--settings` (`hooks::ClaudeSettings`), lo stesso degli
  hook. Senza hook (punto 1 a `false` o Claude senza session-id) il file ha il solo `theme`. Shell e altri
  agenti non ricevono mai `--settings`. Il tema vale per i terminali che partono dopo: uno già aperto
  tiene quello con cui è nato.
- **Integrazione della shell** (`terminal/shell_integration.rs`): solo per il programma Shell e con
  «Segni sulle righe tue» acceso. Gli script sono costanti nel binario, scritti in
  `<data>/shell-integration/` (riscritti solo se cambiano). zsh: `ZDOTDIR` puntata lì; il nostro
  `.zshenv` rimette la tua `ZDOTDIR` (o la toglie), carica il tuo `.zshenv`, e i nostri `precmd` /
  `preexec` si aggiungono al primo prompt, dopo `.zprofile`, `.zshrc` e `.zlogin`, senza togliere i
  tuoi. bash: `--init-file` con uno script che fa ciò che fa il login e poi aggiunge `PROMPT_COMMAND` e
  una trap `DEBUG` (se ne hai già una, niente segni). fish: `-l --init-command`. Altre shell: niente.
- **Segni** (`src/terminal/marks.ts`): xterm riceve OSC 133 `A`/`B` (prompt), `C` (comando partito: il
  segno si mette sulla riga del prompt), `D;n` (n ≠ 0: rosso). Una decorazione per segno (classe
  `cortex-mark`, barretta in `index.css`) e un segno nel righello. Per Claude, senza OSC 133: le righe
  che cominciano con `❯ ` fuori dal riquadro d'input (fra due righe `─`). Il ripiego si spegne da solo
  (`promptSubmitted`, evento `terminal-activity` dall'hook `UserPromptSubmit`): se 600 ms dopo un tuo
  invio non è arrivata nessuna riga `❯ ` nuova, quel terminale non le scrive e non si cercano più.
  ⌘↑/⌘↓: il segno prima o dopo la riga in cima alla vista, portato in alto. «Solo i miei» nella barra
  di ricerca: cerca il testo solo sulle righe segnate (dalla vista corrente in giù o in su).
- **Bordo**: il terminale sta in un riquadro col raggio del tema e un margine sullo sfondo del terminale,
  invece di toccare i bordi.

### Provare la ripresa a mano (T11)

Dati isolati in `/tmp` (mai la cartella vera), shell `/bin/sh`, Claude finto:

```sh
P=/tmp/cortex-tauri-t11-prova
mkdir -p $P/home $P/progetti/alfa $P/progetti/beta
echo '# alfa' > $P/progetti/alfa/README.md; echo '# beta' > $P/progetti/beta/note.md
run() { HOME=$P/home SHELL=/bin/sh CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=$P/finto.log CORTEX_DATA_DIR=$P/dati src-tauri/target/debug/cortex-tauri }
run
```

Aggiungi i due progetti. In **alfa**: tab Terminale, + Nuovo terminale › Shell (lascialo vivo) e un
secondo › Claude Code; scegli la shell. In **beta**: tab File, apri `note.md`; barra 2 › File. Sposta e
ridimensiona la finestra. Passa da alfa a beta e indietro: ognuno ha il suo posto. Esci (⌘Q) e rilancia
`run`: la finestra si apre già lì, sei su beta con `note.md` aperto, alfa ha il tab Terminale con i due
terminali «In pausa · riavvio» e **nessun processo** (`pgrep -fl $P` non mostra né `sh` né il finto).
`cat $P/dati/tauri-state.json` mostra il posto di ciascuno e `liveTerminals`. Poi Impostazioni ›
Terminale › «Riapri i terminali che erano vivi», esci e rilancia: aprendo alfa ripartono entrambi (con
il tetto a 1, Impostazioni › Terminale › «Agenti vivi al massimo», parte solo il più recente fra gli
agenti; nel log del finto `--resume <id>`). Ricadute: a Cortex chiuso cancella `note.md`, rilancia: tab
File, l'albero e la riga ««note.md» non c'è più». Massimizza (doppio clic sulla barra), esci, rilancia:
si riapre massimizzata. La cartella in `/tmp` fa vedere il banner giallo (chiudibile) e la riga in
Impostazioni › Dati, con «Mostra nel Finder». Alla fine `rm -rf $P`.

### Try T13b by hand

Nothing to click: T13b changes no behavior. Check the code and the check itself:

```sh
scripts/check-english.sh            # check-english: ok, N files, no Italian in comments, names or script messages
scripts/check-english.sh --count    # on failure: findings per file
T=/tmp/cortex-tauri-t13b-try; rm -rf $T; mkdir -p $T/scripts $T/src
cp scripts/check-english.mjs $T/scripts/
echo '// Salva la chat sul disco.' > $T/src/a.ts
echo '// Writes `registro/<date>.md` via --esegui.' > $T/src/b.ts
node $T/scripts/check-english.mjs   # exit 1: src/a.ts:1 word «salva»; b.ts passes (backticks, --flag)
rm -rf $T
```

To see that stored values did not move, run any smoke (`scripts/smoke-t7.sh` writes a run whose
notary still says `"kind":"giro"`, `"passo"`, `"cancello"`), or open old data with the app as in «Try
T13a by hand».

### Try T13a by hand

Isolated data in `/tmp` (never the real folder), a fake HOME, the fake Claude:

```sh
P=/tmp/cortex-tauri-t13a-try
mkdir -p $P/home $P/sample/notes && echo '# Sample' > $P/sample/CLAUDE.md
HOME=$P/home SHELL=/bin/sh CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=ok \
  FAKE_CLAUDE_LOG=$P/fake.log CORTEX_DATA_DIR=$P/data src-tauri/target/debug/cortex-tauri
```

Add `$P/sample` as a project and walk: rail (Attention, Running, Projects, Bots, All, New bot, Add
project, Settings), the tabs Chat · Terminal · Files · Agents, a new chat (send «hello»: the fake
answers), the mode menu (Read · Plan · Edit), a terminal, the files, the agent map and the
Marketplace, New session (the folder is not a git repository: the page says so in English),
Attention, Running, All bots, New bot (templates Tester, Reviewer, Documentarian, Blank), every
Settings tab. Old Italian data (chat titles, messages, notary entries of old runs) is shown as it is;
the interface around it is English. At the end `rm -rf $P`.

### Try T12 by hand

Isolated data in `/tmp` (never the real folder), fake Claude, a git repo in `/tmp`:

```sh
P=/tmp/cortex-tauri-t12-try
mkdir -p $P/home $P/alfa && echo '# alfa' > $P/alfa/README.md
git -C $P/alfa init -q -b main && git -C $P/alfa add -A && \
  git -C $P/alfa -c user.name=Test -c user.email=test@example.invalid commit -q -m start
echo '{"jsonrpc":"2.0","id":20,"method":"tools/call","params":{"name":"cortex_start_session","arguments":{"projectID":"<PROJECT ID>","prompt":"fix the tests [scenario:slow]"}}}' > $P/mcp-in.jsonl
run() { HOME=$P/home SHELL=/bin/sh CORTEX_AGENTS_PATH=/usr/bin:/bin \
  CORTEX_CLAUDE_BIN=$PWD/src-tauri/tests/fixtures/fake-claude FAKE_CLAUDE_SCENARIO=bot_mcp \
  FAKE_CLAUDE_LOG=$P/fake.log FAKE_CLAUDE_MCP=$P/mcp-in.jsonl CORTEX_DATA_DIR=$P/data \
  src-tauri/target/debug/cortex-tauri }
run
```

Add `alfa` as a project, copy its id (Settings › Data shows the folder; `projects.json` has the id)
into `mcp-in.jsonl` in place of `<PROJECT ID>`. New bot from «Tester», mode «Accept edits» (the card
says Sessions wait for approval except in «Full access»), enable it on alfa, «Run now». Attention
shows «… wants to start a Session in alfa: fix the tests [scenario:slow]» with Approve and Reject;
`git -C $P/alfa worktree list` still shows one folder. Approve: «Running» shows the Session for ~2 s,
«by bot <name>» (click it: the bot opens), «alfa · cortex/<slug> · for 1 s». Open a Claude Code
terminal: «Claude Code», «by you», «alfa · project folder». Hover the «Running» icon in bar 1 for the
summary; «Group by who started it» on the page. At the end `rm -rf $P $P/../.cortex-worktrees/alfa`.

## Who started what (T12)

- **Model** (`src-tauri/src/running.rs`): `RunningItem` gains `startedByName` (string or null; null
  only for `user`) and `workdir` (`{ kind: "project" | "session", path, sessionSlug }`, null for a
  bot turn, which runs in the bot folder). In memory only, as before; `ipc-samples/running.json`
  updated. A `Namer` installed by the app resolves names when the list (or the recent list) is read,
  never in `start` (a pipeline run registers its item under its own lock, and the namer reads the
  run). Order: the namer's current name, else the name given at start (schedule time), else a generic
  label («a bot», «a chat», «a pipeline»…).
- **Starter audit** (every place that starts something), tested in
  `tests/t12_running_bot_sessions.rs::starter_audit_every_start_path`:
  - chat turn you send, Retry, «Restart with a summary», a resent turn after Allow → `User` (your
    actions); a chat turn sent by a bot (`cortex_send_to_chat`) → `Bot{id}` (`ChatStore::send_by`);
  - a message in a bot's own chat → `User` (you wrote to the bot);
  - terminal you open, Reopen, T11 «reopen live terminals», «Continue in terminal» → `User` (your
    click; the continued terminal's title already is the chat's, so «from chat» would repeat it);
    terminal opened by a bot (`cortex_open_terminal`) → `Bot{id}` (`OpenSpec.started_by`, first start
    only);
  - Session you start → `User`; Session started by a bot (directly in «Full access» or on Approve) →
    `Bot{id}` (`SessionStore::start_by`), first agent turn only: follow-ups and retries are `User`;
  - bot turn: «Run now» and chat → `User`, schedule → `Schedule` named by its cron time («0 9 * * 1-5»
    → «9:00», other crons verbatim), task from a bot → `Bot{from}`, task result → `Bot{self}`,
    pipeline step → `Pipeline{run}` with the node, named «<pipeline>, step N» (N = position of the
    node) while the run is live;
  - pipeline run started from the UI → `User` (`pipeline_commands.rs`: only the UI starts runs);
  - «Recent runs» of the agentic map: a Session's starter is the one known in this app run, else the
    bot that recorded it in `launchedSessions`, else `User`.
- **UI** (`src/attention/RunningList.tsx`, `model.ts`, `navigate.ts`): line 1 `runningTitle` (drops a
  repeated part), line 2 `startedByText` (a button when there is a source: bot → the bot, chat → the
  chat, pipeline → the run on the Agents tab, schedule → the bot's settings; plain text for you and
  agents), line 3 `whereText` + «for N min». Strings in `src/ui/labels.ts`: navigation-like labels in
  `L` (sentence case, checked by the T9 test), sentence fragments in the new `P`, composed ones in `T`.
- **Proposals** (`src-tauri/src/bots/mcp.rs`): `decide(StartSession)` is `Propose` unless «Full
  access»; not enabled → `Deny` (unchanged). Same file `proposte.json` and fields; one new optional
  field `taskID` (the task the bot was on: on Approve the Session is linked to it). Dedupe for a
  Session: same project + same full prompt + same agent (default `claude`); for other tools the action
  text, as before. Approve/Reject keep recording the decision under the lock before acting.

## Riparti da dove eri (T11)

- **File**: `<data>/tauri-state.json` (`src-tauri/src/app_state.rs`), chiavi `version` (1), `window`
  (`x`, `y`, `width`, `height` in punti, `maximized`, `fullscreen`), `location` (`kind` più `id` per
  progetto e bot), `projects` e `bots` (per UUID: `pane`, `sidebarTab`, `chatID`, `terminalID`,
  `sessionID`, `file`, `sideFile`, `liveTerminals`; le chiavi vuote non si scrivono). Campione completo in
  `ipc-samples/app-state.json`. Lettura indulgente campo per campo: una chiave sconosciuta o un valore
  sbagliato si scarta da solo, il resto regge; un file che non si legge (JSON rotto, versione più nuova)
  va in `tauri-state.json.illeggibile-<data>` e si parte dai predefiniti, con un avviso. `file` e
  `sideFile` solo relativi alla cartella del progetto (niente assoluti, `..`, `~`). Le voci di progetti e
  bot che non ci sono più si tolgono alla scrittura successiva (non se `projects.json` è illeggibile:
  meglio tenerle che perderle). In sola lettura lo stato resta in memoria.
- **Scritture**: un thread `cortex-stato` le accorpa, 500 ms dopo l'ultimo cambio (`STATE_DEBOUNCE`),
  più una alla chiusura (`RunEvent::Exit`), atomiche (`json_io::write_json_atomic`). La vista manda solo
  i luoghi cambiati (`update_state`, confronto per riferimento sugli store, niente polling); `liveTerminals`
  li scrive solo Rust.
- **Migrazione**: senza `tauri-state.json` la `location` viene da `lastLocation` di `tauri-settings.json`;
  il primo salvataggio scrive lo stato e non tocca `tauri-settings.json`. `select` non scrive più
  `lastLocation`.
- **Ripresa** (`src/state/resume.ts`): all'avvio lo stato semina gli store (tab, terminale, Sessione,
  tab della barra 2, chat da riaprire). La prima volta che apri un luogo se ne verificano i riferimenti
  (`file_status` per i file, `list_sessions` per la Sessione, l'indice delle chat, l'elenco dei terminali)
  e si scende di livello come da tabella della spec, con al massimo una riga richiudibile
  (`RestoreNotice`) sotto i tab. Un luogo mai aperto in questa apertura resta su disco com'era.
- **Terminali**: all'uscita (`RunEvent::Exit`), **prima** di qualunque segnale, Rust segna ogni terminale
  vivo `stopReason: restart` (record salvato), mette gli id in `liveTerminals` del suo progetto (shell e
  agenti) e scrive lo stato; poi chiude i processi come prima. Al riavvio quei terminali sono «In pausa
  · riavvio» e **nessuno riparte**: Rust non avvia PTY all'avvio. Con l'interruttore
  (`reopenLiveTerminals` in `terminal-settings.json`) acceso, aprendo il progetto la vista chiede
  `take_live_terminals`: Rust sceglie (non vivi, più recenti prima, agenti fino a `maxLiveAgents` meno i
  vivi, shell sempre) e li toglie dall'elenco; la vista li riapre con `reopen_terminal` (Claude con
  `--resume <id>`, come Riapri di T10a), ognuno col suo canale. Spento: `take_live_terminals` risponde
  vuoto e `liveTerminals` resta per la volta che lo accendi.
- **Finestra** (`src-tauri/src/window_geometry.rs`): in `setup`, prima di `WebviewWindowBuilder`, Rust
  legge `window` e gli schermi (`available_monitors`, `primary_monitor`, `work_area`, in punti con
  `scale_factor`). Visibile se una striscia della barra del titolo (30 pt) tocca uno schermo per almeno
  100×20 pt; altrimenti centrata sul principale e ridotta all'area utile (minimo 900×600). Massimizzata e
  schermo intero si passano al builder; la misura «normale» resta quella di prima. Si salva su `Moved`,
  `Resized`, `CloseRequested` e all'uscita. **Nessun plugin** (`tauri-plugin-window-state` non serve:
  bastano le API di Tauri).
- **Cartella temporanea** (`data_dir::is_temporary`): `/tmp`, `/private/tmp`, `$TMPDIR` e le loro forme
  canoniche. `BootInfo.tempDataDir`; banner `TempDataBanner` (nascosto con `CORTEX_SMOKE`) e riga gialla in
  Impostazioni › Dati, accanto al percorso e a «Mostra nel Finder» (`reveal_data_dir`, `open -R`).
- **IPC**: `load_state` → `AppStateFile`; `update_state(patch)` con `{location?, places}` (chiavi
  `<UUID>` o `bot:<UUID>`; `null`/assente = «niente»); `take_live_terminals(projectId)` → id;
  `reveal_data_dir`. `BootInfo` porta `state`, `stateWarning`, `tempDataDir`. Campioni:
  `ipc-samples/app-state.json`, `app-state-patch.json`, `boot-info.json`.

## Passo zero (da verificare a mano)

Non verificato col CLI vero (né i test né gli smoke lo lanciano). Gli esiti in uso sono le costanti di
`src-tauri/src/claude_session/compat.rs`; se un punto non regge si cambia **solo** lì e si ricostruisce.
Prima, una volta, l'ambiente di prova (tutto in `/tmp`; il primo `claude` chiede il login **in questa
configurazione di prova**, non tocca `~/.claude`):

```sh
export T=/tmp/cortex-passo-zero
rm -rf $T && mkdir -p $T/home $T/cfg $T/out $T/repo
export HOME=$T/home CLAUDE_CONFIG_DIR=$T/cfg
cd $T/repo && git init -q && echo ciao > README.md && git add . \
  && git -c user.name=prova -c user.email=prova@local commit -qm inizio
# cortex-hook vero (lo lascia lì ogni avvio con un terminale Claude, anche scripts/smoke-t10a.sh):
H=/tmp/cortex-tauri-t10a/hooks/cortex-hook; ls -l $H
# Il file --settings come lo scrive Cortex (stessa forma di hooks::settings_value):
cat > $T/settings.json <<JSON
{ "hooks": {
  "UserPromptSubmit": [ { "hooks": [ { "type": "command", "command": "'$H' user-prompt-submit '$T/out/turni.jsonl'", "timeout": 10 } ] } ],
  "Stop": [ { "hooks": [ { "type": "command", "command": "'$H' stop '$T/out/turni.jsonl'", "timeout": 10 } ] } ],
  "Notification": [
    { "matcher": "idle_prompt", "hooks": [ { "type": "command", "command": "'$H' idle-prompt '$T/out/turni.jsonl'", "timeout": 10 } ] },
    { "matcher": "permission_prompt", "hooks": [ { "type": "command", "command": "'$H' permission-prompt '$T/out/turni.jsonl'", "timeout": 10 } ] } ] } }
JSON
# Un hook «dell'utente» nella configurazione di prova (per il punto 2):
cat > $CLAUDE_CONFIG_DIR/settings.json <<JSON
{ "hooks": { "Stop": [ { "hooks": [ { "type": "command", "command": "echo stop-utente >> '$T/out/utente.txt'" } ] } ] } }
JSON
```

1. **`--settings` con `hooks` in modalità interattiva** (`HOOKS_VIA_SETTINGS`, ora `true`).
   `cd $T/repo && claude --settings $T/settings.json`, scrivi `ciao`, aspetta la risposta, poi
   **non scrivere niente per 70 s**, poi `crea il file prova.txt con scritto ok` (in modalità default
   chiede il permesso: non rispondere subito), poi `/exit`. Osserva `cat $T/out/turni.jsonl`: una riga
   `user-prompt-submit` con `"prompt":"ciao"`, una `stop` con `last_assistant_message`, una `idle-prompt`
   dopo ~60 s, una `permission-prompt`; tutte con lo stesso `session_id`. **Regge** se ci sono.
   **Ripiego** (`false`): niente `--settings`, niente cattura (resta il segnaposto «I turni di questo
   tratto stanno nella sessione di Claude»), pausa a silenzio come gli altri agenti.
2. **Gli hook dell'utente restano attivi** (`USER_HOOKS_KEPT`, ora `true`). Nello stesso giro del punto 1:
   `cat $T/out/utente.txt` deve avere una riga `stop-utente` per ogni risposta, **oltre** alle righe
   `stop` di `turni.jsonl`. Se c'è solo uno dei due, `--settings` sostituisce invece di sommare:
   **ripiego** `false` (come il punto 1: Cortex non deve spegnere i tuoi hook).
3. **`--resume <id>` interattivo riprende una sessione nata con `-p`** (`RESUME_FROM_PRINT`, ora `true`).
   `ID=$(uuidgen | tr A-Z a-z); cd $T/repo && claude -p --session-id $ID "ricorda la parola mandarino, rispondi solo ok"`,
   poi `claude --resume $ID` e chiedi `che parola ti ho chiesto di ricordare?`. **Regge** se vedi il
   turno di prima nella storia e la risposta è «mandarino». **Ripiego** (`false`): «Continua nel
   terminale» di una chat già iniziata risponde `notAvailable` e la chat resta in chat (le chat mai
   iniziate si aprono comunque, con `--session-id`).
4. **`--resume <id>` da un'altra cartella (worktree)** (`RESUME_ACROSS_WORKTREES`, ora `false`, cioè
   il ripiego). `git -C $T/repo worktree add -q $T/wt -b prova && cd $T/wt && claude --resume $ID`,
   stessa domanda del punto 3. **Regge** se riprende (risponde «mandarino»); non regge se dice che la
   sessione non c'è o ne apre una vuota. Se regge: `true`, e una chat già iniziata che passa a una nuova
   Sessione la segue e riprende con `--resume` nella worktree. **Ripiego** in uso: «Riparti con un
   riassunto» (nuova chat, nuovo id, nella worktree; la vecchia chat resta intatta).
5. **(T10b) `--settings` con `theme`** (`THEME_VIA_SETTINGS`, ora **`true`**, come dice la
   documentazione: è la strada principale di T10b). Prima annota il tema memorizzato:
   `grep -rho '"theme": *"[^"]*"' $CLAUDE_CONFIG_DIR > $T/out/tema-prima.txt`. Poi, nel Terminale di
   macOS (o in iTerm) con un profilo dalla palette ANSI riconoscibile:
   `cd $T/repo && claude --settings '{"theme":"light-ansi"}'`, `/exit`, e
   `claude --settings '{"theme":"dark-ansi"}'`, `/exit`. **Regge** se: la TUI usa i 16 colori del
   profilo invece dei suoi (cambiando il profilo cambiano anche i colori di Claude), `/config` mostra
   `light-ansi` / `dark-ansi`, e dopo l'uscita `grep -rho '"theme": *"[^"]*"' $CLAUDE_CONFIG_DIR | diff
   $T/out/tema-prima.txt -` non stampa niente (il tema non si è memorizzato). Prova anche il file come lo
   scrive Cortex, con gli hook **e** il tema insieme: `jq '. + {theme:"dark-ansi"}' $T/settings.json >
   $T/settings-tema.json && claude --settings $T/settings-tema.json`: tema applicato e righe in
   `$T/out/turni.jsonl` come al punto 1. Prova dentro Cortex (nessun dato vero: tutto in `/tmp`):
   ```sh
   CORTEX_CLAUDE_BIN=$(command -v claude) CORTEX_DATA_DIR=$T/cortex \
     ~/wip/personal/cortex/tauri/src-tauri/target/debug/cortex-tauri
   ```
   (con `HOME` e `CLAUDE_CONFIG_DIR` di prova già esportati; `command -v claude` va lanciato **prima**
   di cambiare `HOME`, se il PATH dipende dal tuo profilo). Aggiungi il progetto `$T/repo`, + Nuovo
   terminale › Claude Code: i colori di Claude seguono il tema del progetto; Impostazioni › Terminale ›
   Colori › «Classici» e un terminale Claude nuovo: colori di xterm. **Ripiego** (`false`): niente
   `theme` nel file, Claude usa il suo tema; il terminale prende comunque la palette (la TUI disegna in
   truecolor sopra, e restano i segni sulle righe `❯ `).
6. **(T10b) Tema personalizzato senza scrivere in `~/.claude`** (`THEME_PLUGIN_DIR`, ora `false`). Il
   formato che Cortex scriverebbe sta in `src-tauri/src/claude_session/theme.rs` (costanti
   `PLUGIN_MANIFEST`, `PLUGIN_THEMES`, `USER_MESSAGE_KEY`), **non verificato**. Prima guarda se esiste:
   `claude --help | grep -i -E 'plugin-dir|theme'` e, nella TUI, `/theme`. Poi lo stesso plugin a mano:
   ```sh
   P=$T/plugin; mkdir -p $P/.claude-plugin $P/themes
   echo '{"name":"cortex","version":"1.0.0"}' > $P/.claude-plugin/plugin.json
   echo '{"name":"Cortex chiaro","base":"light-ansi","colors":{"userMessageBackground":"#dbd9e6"}}' > $P/themes/cortex-chiaro.json
   ls -R $CLAUDE_CONFIG_DIR > $T/out/cfg-prima.txt
   cd $T/repo && claude --plugin-dir $P --settings '{"theme":"custom:cortex:cortex-chiaro"}'
   ```
   Scrivi una riga. **Regge** se il tuo messaggio ha la fascia lilla tenue (o comunque lo sfondo
   cambia), `/theme` elenca «Cortex chiaro», e dopo `/exit` `ls -R $CLAUDE_CONFIG_DIR | diff
   $T/out/cfg-prima.txt -` non mostra file del tema. Se il formato è un altro, correggi le costanti in
   `theme.rs` e rifai il giro con quello. Se regge: `THEME_PLUGIN_DIR = true`; Cortex scrive il plugin in
   `<data>/claude-theme/` (mai sotto `~/.claude`) e passa `--plugin-dir` più
   `"theme": "custom:cortex:cortex-chiaro"` / `cortex-scuro`. **Ripiego** in uso: `light-ansi` /
   `dark-ansi` più le barrette di xterm sulle righe `❯ `.

**Nota T11** (nessuna costante nuova: la ripresa usa gli esiti sopra). «Riapri i terminali che erano
vivi» e Riapri di un terminale «in pausa · riavvio» passano `--resume <id>` come Riapri di T10a: per le
chat iniziate con `-p` vale il **punto 3**. In più, una sessione nata **nella TUI** e chiusa da Cortex
all'uscita (SIGHUP, poi SIGTERM e SIGKILL a intervalli) deve riprendere:
`ID=$(uuidgen | tr A-Z a-z); cd $T/repo && claude --session-id $ID`, scrivi `ricorda la parola
mandarino, rispondi solo ok`, aspetta la risposta; da un altro terminale (stessi `HOME` e
`CLAUDE_CONFIG_DIR`) `pkill -HUP -f "session-id $ID"`; poi `claude --resume $ID` e chiedi `che parola ti
ho chiesto di ricordare?`. **Regge** se risponde «mandarino». Se non regge, il terminale si riapre con
una sessione vuota (nessun dato perso: la chat e i turni catturati restano); il ripiego sarebbe
`RESUME_FROM_PRINT = false` in `compat.rs`, che però spegne anche «Continua nel terminale» delle chat
iniziate.

Alla fine: `unset HOME CLAUDE_CONFIG_DIR` (o chiudi il terminale) e `rm -rf $T`.

## Chat

- Eseguibile: `CORTEX_CLAUDE_BIN`, altrimenti `claude` dal PATH della shell di login (`$SHELL -l -c
  'command -v claude'`, una volta, timeout 5 s, l'ambiente non si stampa). Argomenti come
  `ClaudeChatRunner` (prompt come argomento di `-p`; `--setting-sources user` o `user,project,local`
  con i server MCP del progetto; `--tools`/`--allowedTools`/`--disallowedTools` dalla modalità e dai
  permessi).
- Processo nel suo gruppo (`process_group(0)`), stdout e stderr sulla stessa pipe; Stop = SIGTERM al
  gruppo, SIGKILL dopo 1,5 s; timeout di inattività 120 s con un solo timer (`recv_timeout`) →
  «bloccato?» con Attendi (riarma) e Stop. All'uscita dell'app: Stop di tutti i turni (al massimo 3 s).
- Lock (`lock.rs`): per percorso canonico, guardia con `Drop` (rilascio su fine, Stop, crash, SIGKILL).
  In Modifica, se la cartella è occupata, il turno gira in sola lettura e la chat lo scrive.
- Riquadro: compositore che cresce fino al 40% della finestra (Invio invia, ⇧Invio a capo, IME
  rispettata), messaggio dell'utente subito visibile, eventi accodati e applicati **una volta per
  fotogramma** (`requestAnimationFrame`, con un timer di 50 ms di riserva perché a finestra nascosta
  rAF può non arrivare), blocchi chiusi del messaggio in cache (`src/chat/blocks.ts`, la coda aperta
  è testo semplice), lista virtualizzata oltre 200 elementi, strumenti consecutivi in una riga
  «▸ N strumenti usati», scroll che segue il fondo solo se eri in fondo («↓ nuovi messaggi»), piè
  «cartella: … · modalità ▾» con il proprietario del lock. A fine turno la chat si rilegge dal disco.
- Barra 2 › Chat: + Nuova chat, 5 recenti per ultima attività, Archiviate richiudibile (archiviate a
  mano, ferme da 4 giorni — regola di **vista**, nessun file cambia — e quelle oltre le prime 5),
  menu Rinomina / Archivia / Duplica, pallino se risponde. Aprire un progetto riapre la chat più
  recente.

## Terminale

- `pty/`: `portable-pty`, figlio capogruppo (`setsid`), dimensioni fissate prima dell'avvio, `TERM=
  xterm-256color`, `TERM_PROGRAM=Cortex`, `COLORTERM=truecolor`. L'uscita si legge con
  `waitid(WNOWAIT)`: il pid resta del figlio finché i segnali possono servire. Chiusura: SIGHUP →
  SIGTERM → SIGKILL ogni 2 s, al gruppo del figlio e a quello del job in primo piano; dopo la raccolta
  del figlio solo ai gruppi (un pid riusato non viene mai colpito). Claude riceve prima due Ctrl+C e
  2 s di tempo (spec bot §12.3). All'uscita dall'app: tutti chiusi entro 3 s, poi SIGKILL a chi resta.
- Comando come `TerminalCommandBuilder`: la shell di login (`$SHELL -l`, o quella delle impostazioni)
  esegue lo script di lancio; gli agenti con il PATH del rilevamento; Claude con `--session-id` la prima
  volta e `--resume` dopo il primo invio (⇧Invio non conta), renderer da `claudeRenderer`.
- Lock: un terminale con un agente prende il lock della cartella (`terminale <id>`) e lo rende
  all'uscita; cartella occupata → «avviare comunque?» prima di creare qualcosa. Un worktree sparito →
  il terminale riparte nella cartella principale con un avviso.
- Vista: un'istanza xterm per terminale, che sopravvive al cambio di scheda o progetto; aperta solo
  quando la vista conosce la sua griglia vera. WebGL se regge, DOM al primo errore (anche a contesto
  perso) e per tutti i terminali dopo; l'interruttore delle Impostazioni vale per quelli nuovi.
  ⌘C copia se c'è una selezione, ⌘V incolla, ⌘F cerca, ⌘+/⌘− dimensione del carattere.

## Sessioni

- Come `WorktreeService`/`SessionStore`: progetto git obbligatorio; branch `cortex/<slug>` (slug dal
  titolo o dalla prima riga del task; `-2`, `-3`… se occupato), worktree in
  `<repo>/../.cortex-worktrees/<progetto>/<slug>`; agente nel worktree con il lock `sessione <id>`,
  stdout e stderr nel log e sul Channel. Gli argomenti con flag che saltano i permessi si rifiutano
  (controllati sui modelli del provider, prima di sostituire prompt e worktree).
- Diff: il worktree contro il merge-base con il branch di partenza (commit, modifiche non committate
  e file nuovi non tracciati), per file e a blocchi, troncato oltre 4.000 righe per file; worktree
  sparito → `git diff <base>...<branch>`.
- Approva: worktree e repository principale puliti, poi `git merge --no-ff` nel branch di partenza;
  conflitto → `merge --abort` e nulla cambia. Dopo il merge: worktree e branch rimossi, Sessione
  `completed` con il commit di merge. Scarta: worktree e branch via anche con modifiche. Una sola
  operazione git alla volta per repository.
- Log: un solo ascoltatore per Sessione; riaprendo il riquadro si riceve la coda del log (dal file e
  dalla memoria per il turno in corso) più il seguito sul Channel, senza buchi né doppioni.

### Claude finto

`src-tauri/tests/fixtures/fake-claude` (solo `sh`): scrive righe stream-json prese dai campioni dei
test Swift. Scenari: `ok`, `tools`, `denial`, `session_missing`, `silence`, `crash`, `malformed`,
`login_expired`, `slow` (un delta ogni 50 ms, 20 KB), più `network` e `ignore_term` (ignora SIGTERM).
`FAKE_CLAUDE_SCENARIO` o `[scenario:nome]` nel prompt; argv e cwd in `FAKE_CLAUDE_LOG` (a capo
interni a un argomento scritti come `\036`). Il caso «CLI assente» usa un percorso inesistente. Né i
test né gli smoke lanciano mai il `claude` vero.

T10a, **modalità interattiva** (senza `-p`, come la TUI nel PTY): registra argv e cwd, stampa
`claude-finto pronto> `, fa l'eco delle righe (`eco: <riga>`), esce su `/exit` (0) e `/crash` (3),
`/permesso` chiede un permesso; tace da fermo, con `FAKE_CLAUDE_SPINNER=1` scrive un carattere ogni 200
ms, con `FAKE_CLAUDE_WORK_MS` «lavora» in silenzio fra `UserPromptSubmit` e `Stop`. Con `--settings
<file>` copia il file in `$FAKE_CLAUDE_LOG.settings` e lancia gli hook dichiarati con un JSON su stdin
come quello documentato (`session_id`, `prompt`, `last_assistant_message`, `message`):
`UserPromptSubmit` a ogni riga, `Stop` dopo l'eco, `Notification` `idle_prompt` dopo
`FAKE_CLAUDE_IDLE_MS`, `permission_prompt` su `/permesso`.

T10b: dopo `UserPromptSubmit` e prima dell'eco stampa la riga com'è, `❯ <riga>` (come la TUI vera
mostra i tuoi messaggi), salvo con `FAKE_CLAUDE_NO_ECHO=1`; il file `--settings` copiato nel log porta
anche `theme`.

## Temi

`src/themes/themes.css` e gli asset (font Jost ed EB Garamond woff2 con licenze OFL, loghi, token
TeamSystem e SacredSpace) sono copiati da `prototype-ux/src/themes/`. Incorporati: `system` (Cortex
Chiaro/Scuro), `teamsystem`, `sacredspace`. Risoluzione come `ThemeResolver` Swift: progetto → app →
`system`, saltando gli id che non si sanno disegnare (sconosciuti, o personalizzati senza token validi). La
variante globale (Auto/Chiara/Scura; per SacredSpace Auto/Carta/Inversa) vale per tutti. Il selettore
mostra cinque schede dal vivo: «Come il sistema», Chiaro, Scuro (= `system` + variante), TeamSystem,
SacredSpace. La radice e la barra 1 seguono il tema dell'app; barra 2 e riquadro quello del progetto.
**Temi personalizzati (T3).** `themes.rs` valida i JSON di `<data>/Themes/` come `DesignTokens.decode`
+ `validate` di Swift (stesso ordine dei controlli, stessi messaggi e percorsi, es. «colors.accent.light:
«rosso» non va bene, serve un colore «#RRGGBB» o «system:nome».»), con i ripieghi di `system` per le
chiavi mancanti; i file non validi finiscono negli errori elencati in Impostazioni › Aspetto.
`import_theme` rifiuta gli id riservati (`system`, `teamsystem`, `sacredspace`) e la sola lettura.
Nel WebView un tema personalizzato si disegna sul look Cortex con `data-theme="<id>"` e un `<style>`
generato (`src/themes/custom.ts`): accento, superfici, inchiostro, righe, successo, errore, carattere,
raggi; i colori `system:` con un valore fisso su macOS (red, blue, …) prendono quel valore, i semantici
(`secondary`, `separator`, …) lasciano il colore di Cortex. Si sceglie fra le schede del selettore e, per
progetto, nella barra 2.

## Smoke

`scripts/smoke-t13b.sh` (T13b, starts no app): runs `scripts/check-english.sh` on the tree (must
print `check-english: ok, …`), then copies the checker to `/tmp/cortex-tauri-t13b` with a tree that
holds only allowlisted names (must pass) and one with an Italian comment, an Italian Rust test name
and an Italian `echo` (must fail on exactly those three files). Last line `t13b: ok`.

`CORTEX_SMOKE=english` (T13a, debug only; `scripts/smoke-t13a.sh`): data, fake HOME and Trash in
`/tmp`, two projects (one with its folder gone), the fake Claude that nothing calls. The window walks
18 screens (empty chat, a new chat, terminal, files, agent map, Marketplace, new Session, Attention,
Running, All bots, the New bot sheet, the five Settings tabs, the project with a missing folder, an
error from Rust) and looks for Italian in every text node and labelling attribute
(`src/ui/italian.ts`), with only the project names and paths as allowlist. Rust prints
`{"smoke":"ok","italianStrings":0,"screens":18}`; otherwise `"smoke":"error"` with what was found,
which screens did not appear and the error. The script also checks that the fake Claude never ran,
the missing folder was not created, the Trash is untouched and the lock is gone.

`CORTEX_SMOKE=bot-session-proposal` (T12, debug only; `scripts/smoke-t12.sh`): data, HOME, Trash and
a git repo in `/tmp`, fake Claude for the bot turn and the Session agent. The UI creates «Reviewer»
from «Tester» in «Accept edits», enables it, «Run now»; the fake bot calls `cortex_start_session`
twice with the same prompt through the relay. The UI waits for the `botProposal` Attention, asks the
worktree count, approves via `resolve_attention`; Rust waits for the Session item and prints
`{"smoke":"ok","proposal":true,"worktreesBefore":0,"approved":true,"worktreesAfter":1,"startedBy":"bot","startedByName":"Reviewer"}`.
The script also checks from outside: both MCP answers are `pendingApproval` with the same proposal
id (the second `created: false`), two fake processes in all (bot turn + Session agent after Approve),
two `git worktree list` entries, the proposal `approved`, nothing left in `.run/`, Trash untouched.


`CORTEX_SMOKE=chat` (solo build di debug: `smoke_chat_report` non esiste in release): il frontend
crea una chat nel primo progetto, invia «ciao» dall'interfaccia, aspetta `finished`; Rust rilegge la
chat **dal disco** e stampa `{"smoke":"ok","chatFile":true,"messages":2,"tools":2,"resumeNext":true}`
(`messages` = utente + Claude), uscita 0; timeout 30 s. `scripts/smoke-t1.sh` controlla anche il log
del finto (una chiamata, `--session-id`, Lettura, cwd = cartella del progetto) e i file scritti.

`CORTEX_SMOKE=1`: finestra nascosta (`visible(false)`, il JS di WKWebView parte lo stesso: verificato),
il frontend conta nel DOM i quadrati dei progetti e i segni «mancante» e chiama `smoke_report`; Rust
stampa una riga JSON ed esce con 0. Campo in più rispetto alla spec: `lock` (il lock esisteva al
momento del rapporto). Se il frontend non risponde in 15 s: `{"smoke":"timeout",…}` e uscita 1
(verificato con un binario senza frontend incorporato).

`CORTEX_SMOKE=terminal` (T2, solo debug): il frontend apre un terminale `/bin/sh` nel primo progetto
dall'interfaccia, scrive `echo cortex-ok` e aspetta l'output dal Channel, poi lo chiude; Rust stampa
`{"smoke":"ok","received":true,"closed":true,"terminalsFile":true}`. `CORTEX_SMOKE=session`: con un
agente finto (provider personalizzato in `agents.json`) crea una Sessione, aspetta la fine, chiede il
diff, approva; Rust rilegge `sessions.json` dal disco e stampa
`{"smoke":"ok","status":"completed","diffFiles":1,"mergeParents":2,"worktreeRemoved":true,"branchRemoved":true}`.
`scripts/smoke-t2.sh` controlla anche il file dei terminali, i processi rimasti, il merge (primo
genitore = base), il log della Sessione e il repo pulito. HOME finto, git senza configurazione
globale, PATH degli agenti fisso a `/usr/bin:/bin`.

`CORTEX_SMOKE=attention` (T3, solo debug): il frontend apre nel primo progetto un terminale `gemini`,
che in `agents.json` punta a un agente finto in `/tmp` (stampa, BEL, `sleep`); aspetta l'Attenzione di
quel terminale, la fa rileggere dal disco a Rust (`smoke_attention_file`: deve essere aperta), la
risolve con «Ho visto»; Rust rilegge `attentions.json`, chiude il terminale e stampa
`{"smoke":"ok","created":true,"persistedOpen":true,"resolved":true,"kind":"terminalBell"}`.
`scripts/smoke-t3.sh` ricontrolla il file da fuori (una sola Attenzione, del terminale, del progetto,
risolta, formato Swift) e che non restino agenti finti vivi.

`CORTEX_SMOKE=files` (T4, solo debug): `scripts/smoke-t4.sh` prepara in `/tmp` un progetto con 2.000
note in 20 cartelle, `big/200k.md`, `big/2m.md` e `watch.md`; il WebView (finestra nascosta, codice in
`src/files/smoke.ts`) seleziona il progetto, apre la scheda File e misura: task più lungo sul thread
della UI durante scansione e disegno dell'albero (`scanMaxTaskMs`, battito su MessageChannel, con il
numero di battiti), primo fotogramma da `openFile` al testo nel DOM di CodeMirror a 200 KB e 2 MB,
40 tasti nella nota da 2 MB (transazione + layout forzato, mediana e massimo), autosalvataggio su
disco, un file scritto da fuori (senza rename) → nota aperta aggiornata e file nuovo nell'albero.
Rust controlla le soglie dei criteri (50, 100, 100, 16, 300, 300 ms, ≥ 2.000 note, salvato) e stampa
`{"smoke":"ok",…}` con le misure; lo script ricontrolla da fuori la nota grande (40 caratteri in
testa, nient'altro di cambiato, niente CR), il file nuovo e l'assenza di temporanei. In modalità smoke
la finestra ha `background_throttling` disattivato; i `setTimeout` restano comunque allineati a ~1 s a
finestra nascosta (WebKit), per questo le misure non usano timer.

`CORTEX_SMOKE=bot` (T5, solo debug): `scripts/smoke-t5.sh` prepara in `/tmp` due progetti («prova» e
«altro»), un HOME finto, un Cestino finto e le richieste del finto (`FAKE_CLAUDE_MCP`: stato di
«prova», `cortex_propose` su «prova», `cortex_start_session` su «altro», `cortex_remember`). Il
WebView crea il bot dal template «Tester» (`create_bot`), lo abilita su «prova», «Esegui ora»;
il Claude finto (scenario `bot_mcp`) legge `--mcp-config` e parla con il server attraverso il relay
dell'app. Rust rilegge registro, `attentions.json` e `bot.json` e stampa
`{"smoke":"ok","completed":true,"created":true,"enabled":true,"mcpCalls":true,"memoryAttention":true,"proposalAttention":true,"registro":1}`.
Lo script ricontrolla da fuori: un turno solo, cwd = cartella del bot, `--tools Read,Glob,Grep`,
`--strict-mcp-config`, Bash/Edit/Write vietati, `--add-dir` = solo «prova», configurazione MCP sparita,
`initialize` del server «cortex», proposta accettata, **«altro» rifiutato**, `.run/` vuota, Cestino
intatto.

`CORTEX_SMOKE=agentic` (T6, solo debug): `scripts/smoke-t6.sh` prepara in `/tmp` un HOME finto con
`~/.claude/agents/utente.md` («fuori-segreto-utente»), i progetti «ricco» (istruzioni, agenti Claude e
Qwen, un link in `.claude/agents` che porta nel HOME, comando, skill, hook, memoria del revisore, un
server MCP che se partisse lascerebbe `/tmp/cortex-tauri-t6-mcp-partito`), «minimale», «vuoto» e
«grande» (5.000 file + 3 agenti). Il WebView crea una chat «Giro col revisore» e il bot Tester abilitato
su «ricco» con «revisore» nella SOUL.md, apre la mappa, il dettaglio del revisore (Usato da), fa una
bozza, cambia il file da fuori, salva (→ banner), apre «vuoto», misura la scansione di «grande» (IPC
compreso). Rust ricontrolla dal disco che il file in conflitto sia quello scritto da fuori e stampa
`{"smoke":"ok","conflictKept":true,"bigScanMs":10,"counts":{"agents":3,"instructions":2,"mcp":1,…},"homeLeak":false,"mcpStates":["non provato"],"usedBy":["chat","bot"],…}`.
Lo script ricontrolla da fuori conteggi, nessuna fuga dal HOME, server MCP mai partito, link intatto,
Cestino intatto, lock rimosso.

`CORTEX_SMOKE=pipeline` (T7, solo debug): `scripts/smoke-t7.sh` copia la Fonderia dei test in un repo
git in `/tmp/cortex-tauri-t7-fonderia` (HOME finto, `GIT_CONFIG_GLOBAL=/dev/null`). Il WebView apre la
mappa e la pipeline (12 nodi sulla lavagna), Avvia con la conferma del COMMAND, aspetta «Validatore del
piano» in attesa con Approva/Respingi, l'Attenzione e la voce di «In corso», poi «Leggi con l'AI» con
la proposta del finto (nuova pipeline «Revisione di sicurezza», con testo intorno al JSON e un id
d'agente in minuscolo), validata, Accetta. Rust ricontrolla dal disco catena del notaio, `run.json`,
Attenzione e pipeline accettata e stampa
`{"smoke":"ok","notaryOk":true,"notaryEntries":4,"gateWaiting":true,"stepsDone":1,"attention":true,"accepted":true,…}`.
Lo script ricontrolla da fuori: due turni (il piano nel worktree, con il prompt di AIPlanner; la
lettura nel progetto), entrambi `--tools Read,Glob,Grep`, Bash vietato; catena ricucita in Python;
deploy mai eseguito; consegna del piano; giro non più `running` dopo l'uscita; pipeline accettata con
id dell'agente normalizzato, `spec.md` e `questions.md`; repo principale pulito; niente `~/.claude`.

`scripts/smoke-t8.sh` (T8, solo `/tmp`): la «cartella reale» è quella di un HOME finto
(`/tmp/cortex-tauri-t8-home/Library/Application Support/Cortex`), riempita con i dati scritti dagli
store Swift (fixture `tests/fixtures/swift/t8/dati`) più una chat rotta; l'app Swift «aperta» è
un'uscita di `ps` finta (`PASSAGGIO_PS_FILE`), l'istanza viva sul lock è un nostro `sleep`. Controlla:
la prova non cambia nulla e non fa backup; con Swift «aperta» o un'istanza viva rifiuta (uscita 1)
senza scrivere; `--esegui --abilita` con la chat rotta fa un backup identico ma non accende (uscita 3);
l'app di debug senza `CORTEX_DATA_DIR` resta `realDataProtected` e non tocca nulla; con
`--accetta-avvisi` il marcatore si accende e l'app parte `writable:true` (o `swiftAppRunning` se l'app
Swift vera è aperta sul Mac: guardata con `ps`, mai toccata) e toglie il lock all'uscita;
`--abilita` rilanciato a scrittura già accesa con un file rotto esce 3 e dice che la scrittura **resta
accesa**; `--disabilita` → di nuovo protetta; `--ripristina` in prova non cambia nulla, vero rimette i
dati del primo backup (impronta identica, marcatore sparito, i dati di prima messi da parte); un backup
alterato si rifiuta (uscita 4); un ripristino che fallisce a metà (un `ditto` finto in `/tmp` che copia e
poi esce 1) da un backup col marcatore acceso lascia il marcatore **spento** e l'app in sola lettura.
Ogni avvio dell'app deve dare `"smoke":"ok"` (primo disegno), non solo i campi giusti. Infine, se c'è `swiftc`, l'andata e ritorno: compila `genera-t8.swift` con i
sorgenti dell'app in `/tmp/cortex-t8-swift`, controlla che le fixture del repo siano quelle che Swift
scrive oggi, `cargo test --test t8_andata_ritorno` con `CORTEX_T8_SWIFT_DIR`/`CORTEX_T8_TAURI_DIR`,
`genera-t8 leggi` sui file di Tauri (0 problemi = ogni file letto dagli store Swift e riscritto identico)
e confronta i due riassunti.

`CORTEX_SMOKE=idle` (T8, anche in Release; il vecchio `riposo` vale ancora): come `CORTEX_SMOKE=1`, ma dopo il rapporto l'app resta
aperta (finestra nascosta) per misurare la RAM; `scripts/misure-t8.sh` la chiude.

`CORTEX_SMOKE=t9` (T9, solo debug; `scripts/smoke-t9.sh`): progetto e HOME finto in `/tmp` con la cache
dei plugin finta e una trappola in `.claude/projects`. Il WebView apre `note/costi.md` in Live, Lettura e
Sorgente (tabella vera nelle prime due, `|` nella terza), la mappa (agente del plugin «da marketplace
bottega · locale», nessun badge «remoto»), «Leggi con l'AI» (proposta valida col Claude finto, inventario
e nodo con l'origine, nessun «remoto»/«agente mancante»); Rust rifà la scansione dell'app dal disco
(origine marketplace, luogo locale, l'agente c'è fra quelli che un giro può far partire) e stampa la riga.
Lo script controlla da fuori: un solo turno del finto, in sola lettura, nella cartella del progetto, con
l'agente nel prompt e senza il testo della trappola; HOME finto e progetto invariati. In più (T9 §3)
`noRepeats`: in Chat, File, Mappa, «Leggi con l'AI» e Nuova sessione il WebView passa il DOM a
`ui/navCheck.ts` (nessun tab con il nome del titolo, nessun livello uguale al padre); `levels` riporta
cosa si vedeva (cosa, sezione, tab, briciole, titolo) e `repeats` gli eventuali problemi.

`CORTEX_SMOKE=chat-terminal` (T10a, solo debug; `scripts/smoke-t10a.sh`): dati in
`/tmp/cortex-tauri-t10a`, HOME finto, Claude finto. Il WebView crea una chat, invia «ciao», fa
«Continua nel terminale», scrive una riga nel PTY, «Torna alla chat», secondo turno; Rust rilegge chat e
log del finto e stampa `{"smoke":"ok","resumeInTerminal":true,"resumeInChat":true,"spans":1,
"turnsCaptured":1,"leftoverProcesses":0}`. Lo script controlla da fuori: tre chiamate al finto, il
terminale con `--settings`, nessun file di hook o turni rimasto, niente scritto in `$HOME/.claude`, nessun
processo del finto vivo. Lo smoke T8 ha un **passo 9**: i dati scritti dagli store Swift, con le chiavi
di T10a aggiunte, riletti con `genera-t8 leggi`: stesso riassunto (Swift le ignora), e le uniche
differenze sono le chiavi perse riscrivendo.

`CORTEX_SMOKE=terminal-theme` (T10b, solo debug; `scripts/smoke-t10b.sh`): dati in
`/tmp/cortex-tauri-t10b`, HOME finto in `/tmp/cortex-tauri-t10b-home` con un `.zshrc` suo, shell
`/bin/zsh`. Rust fotografa HOME all'avvio (solo se sta sotto `/tmp`). Il WebView apre la shell in
un'istanza xterm vera (non montata: parser, marcatori e decorazioni funzionano lo stesso) col tema del
progetto, controlla i 16 colori (validi, dal tema e non quelli di xterm, con `minimumContrastRatio`
4,5; il contrasto di ciascuno lo provano i test vitest del criterio 1), scrive `echo a` e `false` e conta i segni; Rust
confronta HOME con la foto e stampa
`{"smoke":"ok","ansi16":true,"marks":2,"errorMarks":1,"homeUntouched":true}`. Lo script controlla da
fuori: gli script in `<data>/shell-integration/zsh/`, HOME identico anche dopo l'uscita (`ls -lAT`),
lock rimosso, nessun processo rimasto. Nessun agente, nessun `claude`.

`CORTEX_SMOKE=restore` (T11, solo debug; `scripts/smoke-t11.sh`): due avvii con dati in
`/tmp/cortex-tauri-t11`, HOME finto in `/tmp/cortex-tauri-t11-home`, shell `/bin/sh`. Primo avvio: il
WebView sceglie il progetto, apre una shell e la lascia viva, passa al tab File e apre `README.md`;
Rust sposta e ridimensiona la finestra (nascosta) a 140,120 1100×700, salva ed esce (riga
`{"smoke":"ok","phase":1,"terminalsLive":1,…}`); all'uscita la shell diventa «in pausa · riavvio».
Lo script controlla `tauri-state.json` (`liveTerminals`, `file`), il record del terminale con
`stopReason: restart`, nessun processo rimasto. Secondo avvio: la finestra si crea già nella geometria
salvata (confronto ±2 pt dopo `build`), il WebView aspetta `README.md` aperto e Rust, dopo 500 ms, conta
i processi PTY vivi e i terminali «in pausa · riavvio» del progetto:
`{"smoke":"ok","location":"project","pane":"files","file":true,"terminalsLive":0,"terminalsPaused":1,"windowRestored":true}`.
Lock rimosso, nessun processo rimasto. Nessun agente, nessun `claude`.

## Dipendenze oltre lo stack fisso

| Pacchetto | Versione | Perché |
|---|---|---|
| `chrono` (Rust) | 0.4, solo `std`+`clock` | date ISO 8601: validare `dateAdded` come Swift, scrivere `startedAt` |
| `libc` (Rust) | 0.2 | `kill(pid, 0)` per sapere se il pid del lock è vivo (nessun segnale) |
| `tempfile` (Rust, dev) | 3 | cartelle di test, create solo sotto `/tmp` |
| `@tauri-apps/api` | ^2.13 | `invoke` |
| `@tauri-apps/cli` (dev) | ^2.13 | build locale, niente installazioni globali |
| `@testing-library/react`, `/dom`, `/jest-dom` (dev) | 16 / 10 / 6 | test dei componenti |
| `jsdom` (dev) | ^29 | DOM per vitest |
| `@types/node` (dev) | ^20 | i test leggono `ipc-samples/` con `node:fs` |
| `notify` (Rust, T1) | 8 | watcher di `projects.json` e `sessions.json` (FSEvents), con debounce nostro |
| `uuid` (Rust, T1) | 1, `v4` | id di chat e messaggi, id di sessione di Claude |
| `tauri-plugin-dialog` (Rust, T1) | 2 | finestra di sistema per scegliere la cartella del progetto (porta con sé `tauri-plugin-fs`); permesso `dialog:allow-open` |
| `@tauri-apps/plugin-dialog` (T1) | ^2.9 | lato JS del plugin |
| `@tanstack/react-virtual` (T1) | ^3.14 | lista dei messaggi virtualizzata oltre 200 elementi (prevista dalla spec) |
| `portable-pty` (Rust, T2) | 0.9, MIT | PTY (prevista dalla spec); transitive tutte MIT, Apache-2.0 o BSD-2-Clause (`nix`, `filedescriptor`, `serial2`, `shell-words`, `downcast-rs`, `shared_library`, `lazy_static`, `bitflags`, `cfg_aliases`, `winreg` solo Windows) |
| `@xterm/xterm` (T2) | 6.0.0, MIT | terminale nel WebView (previsto dalla spec) |
| `@xterm/addon-webgl` (T2) | 0.19.0, MIT | renderer WebGL, con ripiego al DOM |
| `@xterm/addon-fit` (T2) | 0.11.0, MIT | griglia dalla dimensione della vista |
| `@xterm/addon-search` (T2) | 0.16.0, MIT | ricerca nel terminale (⌘F) |
| `@codemirror/state`, `view`, `commands`, `language` (T4) | 6.7 / 6.44 / 6.11 / 6.13, MIT | editor delle note (previsto dalla spec) |
| `@codemirror/lang-markdown` (T4) | 6.5.3, MIT | sintassi markdown (prevista dalla spec); porta con sé `lang-html`, `lang-css`, `lang-javascript`, `autocomplete`, `lint`, `@lezer/*`, `style-mod`, `w3c-keyname`, `crelt`, `@marijn/find-cluster-break`, tutte MIT |
| `@lezer/highlight`, `@lezer/markdown` (T4) | 1.2.5 / 1.8.3, MIT | tag dei colori e nodi del markdown per le decorazioni Live |
| `notify-debouncer-full` (Rust, T4) | 0.6, MIT o Apache-2.0 | osservatore dei file (previsto dalla spec), con `file-id` (MIT o Apache-2.0) per seguire le rinomine |
| `sha2` (Rust, T4) | 0.11, MIT o Apache-2.0 | impronta delle note per i conflitti; ottimizzato anche in debug (`[profile.dev.package.sha2]`) |

`rust-version` portata a **1.87** per `std::io::pipe` (stdout e stderr del processo sulla stessa pipe,
come Swift).

Versioni scelte per **Node 20.20** (quello installato): Vite 7, `@vitejs/plugin-react` 5, Vitest 4,
jsdom 29, TypeScript 5.9. Vitest 5 e jsdom 30+ chiedono Node 22.

## Misure

- T1, bundle JS: 345 kB, **108 kB gzip** (T0: 82 kB). CSS 8 kB gzip.
- **Bench streaming** (`src/test/bench.test.tsx`, vitest + jsdom, M-series): 20 KB in 400 delta, per
  delta evento applicato + render della coda: **media 0,3–0,5 ms, massimo 1,6–3,8 ms** su più giri (soglie 2 / 8 ms);
  206 analisi per 206 blocchi chiusi (nessuna rianalisi).
- Smoke T0 isolato < 1 s; smoke T1 (chat completa con il finto) ~0,4 s.
- `cargo test`: 85 test, di cui 22 sui turni con il Claude finto (~3,4 s).
- T2, bundle JS: principale 373 kB / **116 kB gzip**; xterm e la scheda Terminale in un pezzo
  caricato a richiesta, 484 kB / 125 kB gzip. `cargo test`: 155 test; vitest: 86.
- Smoke T2: terminale ~0,9 s, Sessione completa (crea, agente, diff, Approva) ~1,5 s.
- **T4, smoke nel WebView** (binario di debug, finestra nascosta, M-series, più giri): scansione di
  2.004 note 75 ms, task più lungo sul thread della UI **3–5 ms**; primo fotogramma **16–18 ms** a
  200 KB e **51–63 ms** a 2 MB; tasti nella nota da 2 MB **mediana 1 ms**, massimo 7–8 ms; file
  modificato da fuori → nota aperta **66–224 ms** (il margine più stretto: FSEvents + 50 ms di
  raccolta + lettura), file nuovo → albero **76–110 ms**. Smoke completo ~2 s.
- **T4, bench vitest** (`src/test/files-bench.test.ts`, jsdom, senza layout): stato iniziale di
  CodeMirror 1,4 ms (200 KB) e 2,2 ms (2 MB), montaggio 6–7 ms; tasti nella nota da 2 MB mediana
  0,33 ms.
- T4, bundle JS: principale 446 kB / **139 kB gzip**; l'editor (CodeMirror + markdown) in un pezzo a
  parte, 528 kB / 183 kB gzip, precaricato quando si apre la scheda File. `cargo test`: 253 test;
  vitest: 131.

- **T5**: nessuna dipendenza nuova. Bundle JS principale 503 kB / **154 kB gzip** (T4: 139).
  `cargo test`: 283 test (29 sui bot, con turni veri del finto attraverso il relay); vitest: 144.
  Elenco di 50 bot da disco (`list_bots`): **3,7 ms** (test `cinquanta_bot_elenco_veloce`); filtri e
  ricerca su 50 bot nel WebView: 107 filtri in **< 50 ms** (`50 bot: filtri e ricerca in meno di 50
  ms`). Smoke T5 ~0,5 s.

- **T6**: nessuna dipendenza nuova; a `serde_json` (MIT/Apache-2.0, già presente) si aggiunge la
  feature `raw_value`. Bundle JS principale 548 kB / **166 kB gzip** (T5: 154). `cargo test`: 307 test
  (13 di integrazione sulla mappa); vitest: 155 (10 sulla mappa). Scansione del repo da 5.000 file:
  **~6–10 ms** in Rust (`big_repo_under_300_ms_off_the_thread`, in `spawn_blocking`), **~10–12 ms**
  dal WebView con l'IPC (smoke). Smoke T6 ~0,5–1 s.

- **T7**: nessuna dipendenza nuova (`sha2` per la catena del notaio c'era già). Bundle JS principale
  605 kB / **181 kB gzip** (T6: 166). `cargo test`: 339 test (29 sulle pipeline, di cui 3 con il
  Claude finto vero: Fonderia fino al primo HITL e oltre, «Leggi con l'AI»; 1 sul passo di bot via
  `BotRunner`); vitest: 170 (14 sulle pipeline). I 29 test delle pipeline girano in ~2,1 s.
  Smoke T7 ~3,5 s (avvio, worktree, turni).

- **T9**: nessuna dipendenza nuova. `cargo test`: 358 test (7 nuovi in `tests/t9_plugin_locali.rs`:
  mappa, confinamento con registro dei percorsi, dettaglio e Marketplace, «Leggi con l'AI» + giro col
  Claude finto, cartella della cache dall'ambiente, cartella `~` del repo, agenti omonimi). vitest:
  185 + 7 bench (14 nuovi in `src/test/tables.test.tsx`, 1 in `pipelines`, la mappa in `agentic` con
  origine e luogo). Bench con il campo delle tabelle attivo: tasti nella nota da 2 MB
  mediana 0,35 ms (massimo 3,8), primo fotogramma 2 MB 7,2 ms; streaming 0,32 ms di media, 206 analisi per
  206 blocchi. Smoke T9 ~2 s.
  Secondo passaggio (uniformità): nessuna dipendenza nuova; vitest 192 + 7 bench (7 nuovi in
  `src/test/labels.test.tsx`: glossario, ordine dei tab, `chatTitle`, il controllo che trova Chat ›
  Chat su un DOM costruito apposta, e tre giri sull'interfaccia vera: progetto in Chat/File/Agenti/
  Sessione, bot in tutti i tab, pagine della barra 1); `cargo test` invariato (358). Smoke T9 ~3 s
  (cinque viste in più).

- **T8**: nessuna dipendenza nuova. In `Cargo.toml` il profilo Release ha `strip`, `lto` e
  `codegen-units = 1` (senza: `.app` da 18,4 MB). `cargo test`: 351 test (10 sul passaggio, 1 di andata e
  ritorno con Swift, 1 campione IPC); vitest: 177 (6 sull'interruttore, 1 sul campione).
  **Misure sul binario Release** (`scripts/misure-t8.sh`, M-series, macOS 27, `CORTEX_DATA_DIR` e HOME
  in `/tmp`, un progetto, finestra nascosta):
  - `.app`: **10,3 MB** (eseguibile 10,25 MB, firma ad hoc) — target < 20 MB.
  - Avvio fino al primo disegno con l'albero dei progetti nel DOM (dall'`exec` alla riga del rapporto):
    **~285 ms** dal secondo avvio in poi (mediana di 6: 282–292 ms in quattro serie, giri da 274 a
    299 ms). Il **primo avvio subito dopo una build** è più lento: 682–743 ms in tre build, **1.169 ms**
    nell'ultima (**sopra** il target). Ipotesi, non verificata: è il primo controllo di macOS sul binario
    appena firmato, più le cache del disco vuote; capita una volta per binario, quindi anche al primo
    avvio dopo un'installazione. Non è un vero avvio «a freddo» misurato (senza `sudo purge` le cache
    restano calde) e la finestra è nascosta: il disegno visibile aggiunge la composizione. Target < 1 s:
    rispettato a regime, non garantito al primo avvio di un binario nuovo.
  - RAM a riposo dopo 5 s: **110–112 MB di footprint** (la colonna «Memoria» di Monitoraggio Attività:
    processo 29 MB + WebContent 56 + GPU 22 + Networking 5); **183–190 MB sommando gli RSS** (che contano
    più volte le librerie condivise). I processi WebKit sono quelli nati insieme all'app (stima: un
    Safari che apre una pagina nello stesso secondo finirebbe nel conto). Finestra nascosta: con la
    finestra visibile il GPU e il WebContent crescono (non misurato). Target < 200 MB.
  - Streaming (bench vitest, jsdom): 20 KB in 400 delta, **media 0,31–0,34 ms, massimo 1,5–1,6 ms** per
    delta (target < 8 ms a fotogramma); 206 analisi per 206 blocchi. I 60 fps nel WebView vero non sono misurati: è un'inferenza dal lavoro per delta, ben sotto i 16 ms di un fotogramma.
  - Nota da 2 MB: primo fotogramma **49–52 ms** nel WebView (`smoke-t4.sh`, binario **di debug**: lo smoke
    dei file non c'è in Release), bench vitest stato 2,3–2,5 ms e montaggio 7–9 ms; tasti mediana
    0,35 ms. Target < 100 ms. In Release non misurato: **stima** uguale o migliore.

## Noti

- **T13a, fake Claude left over by `cargo test`**: once, a fake Claude started by an integration
  test (prompt «scrivi», cwd in `/tmp/cortex-tauri-test-*`) was still alive 30 minutes
  later; `smoke-t10a.sh` counts every fake process on the machine and failed until it was stopped.
  Not reproduced on the next full run; if `smoke-t10a.sh` reports leftover processes, check
  `pgrep -fl fake-claude` first.

- **Verifica su macchina carica** (correzioni dopo T10a). Subito dopo `npm ci` Spotlight reindicizza
  `node_modules` e la suite vitest gira 10–15 volte più lenta (load average fino a 138 su 18 core).
  Per questo: `testTimeout` a 30 s (`vite.config.ts`) e `asyncUtilTimeout` a 10 s (`src/test/setup.ts`),
  che sono solo reti contro i test appesi (i test più lunghi stanno sui 0,4–0,6 s); il test delle
  tabelle in Live forza l'analisi completa di CodeMirror (`forceParsing`) invece di contare sulla
  prima fetta di tempo; la misura «ricerca fra 49 bot < 500 ms» passa dal test d'interfaccia ai
  bench in serie (`src/test/bots-bench.test.tsx`), con la soglia invariata. Lo smoke T4 ha dato
  per qualche minuto un primo fotogramma a 2 MB di 105–135 ms (soglia 100). Il binario di prima di
  T10a, alternato a quello nuovo, dà gli stessi valori (53–76 ms), quindi non è una regressione: la
  soglia resta com'è e il fenomeno è transitorio, con causa non accertata.
- **Sfida e chi viene dopo** (correzioni dopo T11). In `eng → sec → ops` con `sec` che sfida `eng`,
  `ops` partiva appena `sec` consegnava, insieme alla correzione di `eng`: l'ordine dei turni dipendeva
  dallo scheduler e `challenge_makes_one_correction` (`tests/pipeline.rs`) cadeva circa 1 volta su 12
  con la macchina carica. Ora un passo non parte finché un passo a monte (lungo i passaggi) ha una
  correzione in sospeso (`upstream_correcting` in `pipeline/run.rs`), come dice il modello: chi parte
  dopo riceve la correzione. Con la correzione 0 su 25 nelle stesse condizioni; test invariato.
- **T8, verifica e Swift**: la verifica legge ogni file ma decodifica solo quelli che Cortex conosce;
  gli altri (note dei bot, log) sono «letti». Un indice delle chat illeggibile è un avviso (l'app lo
  ricostruisce), non un errore. Il lock di istanza trovato nella cartella è un avviso. `genera-t8.swift`
  usa gli store veri dove si compilano da soli (`ProjectStore`, `ConversationArchive`,
  `ChatPermissionDefaults`); `SessionStore`, `TerminalStore` (AppKit) e `AgentStore` si portano dietro
  mezza app, quindi per Sessioni, terminali e agenti usa gli `StoredFile` ricopiati con gli stessi campi
  ed encoder (come `genera-t2.swift`).
- **T8, il passaggio non sa di un Cortex Tauri aperto in sola lettura** sulla cartella reale (non tiene
  il lock): accendere la scrittura con l'app aperta vale dal prossimo avvio. Un Cortex Tauri
  *installato* aperto si vede da `ps` e ferma lo script; uno lanciato da `target/` no.
- **T8, il marcatore è nella cartella dati** e quindi finisce nei backup fatti dopo; il backup del
  passaggio è fatto prima di scriverlo, così `--ripristina` riporta anche la protezione.
- **T8, `cargo test` e il binario di debug**: `cargo test` ricompila anche `target/debug/cortex-tauri`,
  ma senza `tauri/custom-protocol`: quel binario cerca il server di Vite e gli smoke vanno in timeout.
  Dopo `cargo test` serve di nuovo `npm run tauri build -- --debug --no-bundle`; `smoke-t8.sh` lancia il
  suo `cargo test` con `--features tauri/custom-protocol` per non rovinarlo.
- **T8, verifica come l'app**: `chat-permissions.json` si decodifica con la stessa struttura di
  `PermissionDefaults::load` (struttura sbagliata = `corrupt`, voci scartate = avviso); le chat dei bot
  si confrontano con l'`id` del loro `bot.json`.
- **T8, `kill` nel passaggio**: lo script non manda segnali a nessuno; l'istanza sul lock si guarda con
  `ps -p`. `misure-t8.sh` chiude (SIGTERM) solo l'app che ha avviato lui.

- **T7, argomenti di Claude Code da verificare col CLI vero**: `--tools` (strumenti disponibili) insieme
  a `--allowedTools`/`--disallowedTools` e `--append-system-prompt` sono quelli che conosco; le regole
  con percorso (`Read(./**)`) e il fatto che valgano anche per Glob e Grep sono da confermare; i test
  provano solo che arrivano al finto. Il Claude finto scrive il suo log sotto un lucchetto (`mkdir`)
  perché i passi paralleli lo scrivevano a pezzi mescolati.
- **T7, consegne e notaio nel repo** (`.cortex/pipelines/<id>/runs/<runId>/`), come chiede la spec: si
  versionano con il codice. Ciò che un agente scrive nella consegna (anche un file letto nella cartella
  di lavoro) può finire in un commit: guardarle prima di versionare i giri.
- **T7, worktree del giro** accanto al repo come le Sessioni di T2 (`<genitore>/.cortex-worktrees/<progetto>/`):
  per la Fonderia in `/tmp` è `/tmp/.cortex-worktrees/fonderia/`, che `smoke-t7.sh` pulisce.
- **T7, Ferma su un passo di bot** ferma il giro del bot (`BotRunner::stop`), compreso ciò che il bot
  aveva in coda per quel passo.

- WKWebView di un binario non impacchettato crea le sue cache in `~/Library/WebKit/cortex-tauri` e
  `~/Library/Caches/cortex-tauri` dell'utente vero (non segue `$HOME`). Non è la cartella dati di
  Cortex, che resta intatta; con il bundle (T8) prenderanno il nome dell'identifier.
- `version: 1.0` in `projects.json` si legge in Swift ma non qui: caso teorico.
- Il controllo «app Swift aperta» prima di ogni scrittura vale solo per la cartella reale
  (`CORTEX_WRITE_REAL_DATA=1`): sulla cartella isolata l'app Swift non usa quei file. Così test e
  smoke non dipendono da un'app Swift eventualmente aperta sulla macchina.
- Il test «app Swift che si apre a metà sessione» usa una sonda finta (`ProcessProbe`): nessun
  processo vero viene cercato o toccato nei test.
- Permessi, come Swift (`ChatPermissions.swift`, `PermissionNoticeBox.swift`): «Per il progetto»,
  «impostazioni del progetto» e Modifica sulla cartella principale chiedono una conferma nel riquadro;
  Modifica sulla cartella principale è rifiutata anche da Rust senza conferma (`allow_denied` con
  `confirmMainFolderWrite`, come `set_chat_mode`). Le regole Bash e MCP lasciate aperte in T1 sono
  chiuse in T4: vedi «Permessi».

- T4: l'editor (CodeMirror) non usa `React.lazy` + Suspense: React 19 ritarda di ~300 ms il contenuto
  che sostituisce un ripiego (misurato: primo fotogramma 333 ms invece di 17). Il pezzo si precarica e
  si monta appena c'è.
- T4: l'evidenziazione del codice e le decorazioni Live si calcolano solo sulle righe visibili; una
  riga di codice oltre 2.000 caratteri (file minificati) non si colora.
- T4, revisione automatica del diff finito (corretta prima del commit): regole `:*` aggirabili con
  alias, `+toolchain` e sottocomandi non elencati (ora elenco di cose ammesse); una rinomina o uno
  spostamento esterno durante un salvataggio lasciavano la nota bloccata («Salvataggio…» per sempre:
  ora timer, salvataggi in volo e controlli del disco vanno per identità della nota, `uid`, e una
  rinomina aspetta il salvataggio in corso); nessun salvataggio all'uscita (ora `flush-files`); una
  rinomina solo di maiuscole su un volume che le distingue poteva sostituire un altro file (ora
  controllo dell'inode, verificato solo dal codice: `/tmp` non distingue le maiuscole); un evento del
  disco durante il proprio salvataggio poteva dare un conflitto falso (ora si ricontrolla dopo).
  Resta: fra il controllo «esiste già» e la `rename` di una rinomina normale c'è una piccola finestra
  (nessun `renamex_np(RENAME_EXCL)`).

- Non fatti in T2: nessuna contropressione PTY → WebView (un programma che scrive senza sosta riempie
  la coda del Channel; xterm regge decine di MB/s, ma non c'è un tetto); il locale predefinito dei
  terminali viene da `LC_ALL`/`LANG` (lanciata dal Finder l'app non li ha → `en_US.UTF-8`, mentre
  Swift usa `Locale.current`); se il WebView si ricarica, un terminale vivo perde la vista e
  **Riapri** riavvia il processo (non si riattacca). Attenzioni persistenti da campanella e silenzio:
  T3 (qui solo l'evento `terminal-activity`).
- Diff e controlli di una Sessione eseguono `git` nel worktree, quindi con la sua configurazione
  (il file `.git` del worktree decide la cartella git: `core.fsmonitor`, filtri e `textconv` possono
  eseguire comandi). Una revisione automatica l'ha segnalato. Non è un confine che regge: l'agente
  gira senza sandbox, con i permessi dell'utente, e può già scrivere `.git/config` del repo
  principale o qualunque altro file. Come Swift. Da rivedere se in futuro gli agenti delle Sessioni
  gireranno in una sandbox (allora: `GIT_DIR`/`GIT_WORK_TREE` ricavati dal repo e
  `-c core.fsmonitor=false`).
- Claude nelle Sessioni parte, come in Swift (`AgentProvider.swift`), con `--permission-mode
  acceptEdits --allowedTools "Bash Edit Write Read Glob Grep"`: `Bash` senza restrizioni è
  pre-approvato. Segnalato dalla revisione automatica; lasciato per parità, da decidere insieme
  all'app Swift (regole `Bash(...)` circoscritte, o avviso rosso per un `Bash` nudo in
  `--allowedTools`). Gli agenti delle Sessioni, come i terminali, non ereditano le variabili di una
  sessione di Claude Code da cui Cortex è stato lanciato (`CLAUDECODE`, …): Swift sì.

- **T5, da verificare col CLI vero** (qui mai lanciato): la sola lettura dei turni dei bot si regge
  su `--tools Read,Glob,Grep` e `--disallowedTools`, provati con il finto (argomenti) ma non con
  Claude Code. Claude Code può leggere file **fuori** da cwd e `--add-dir` (lo dice la sua
  documentazione sulla sicurezza), e `Read` in `--allowedTools` non ha percorso: un bot potrebbe quindi
  leggere file di progetti non abilitati con `Read`, anche se gli strumenti `cortex_*` glieli negano.
  Segnalato dalla revisione automatica; la correzione (regole `Read(<percorso>/**)` per progetto, o
  `--disallowedTools` con percorsi) va scritta dopo averne provato la sintassi sul CLI vero.
- **T5, Cestino**: il bot eliminato va in `$HOME/.Trash` con un `rename` (o copia + rimozione fra
  volumi), non con l'API del Finder: niente «Rimetti a posto», e su macOS recenti `~/.Trash` può
  essere protetta da TCC senza Accesso completo al disco (allora Elimina dà un errore e il bot resta).
  Non provato sul Cestino vero (regola del round: solo cartelle finte in `/tmp`).
- **T5, revisione automatica del diff finito** (corretta prima del commit, ogni punto con un test):
  una chat nuova aperta dal bot ereditava il Bash del progetto e scriveva nella cartella principale in
  «Accetta modifiche» (ora conta come scrittura nella principale →
  `new_chat_with_project_bash_counts_as_main_folder`); compiti che restavano «in corso»
  per sempre se il giro non partiva (→ `task_that_does_not_start_is_closed_and_the_sender_knows`);
  anti-ciclo aggirabile dai giri «esito di un compito» (→ `ping_pong_between_two_bots_stops_at_three_handoffs`,
  che senza la correzione arriva a 40 giri); proposte e memoria lette e riscritte senza lock fra turno
  e UI, con una proposta eseguibile due volte (→ `proposal_approved_twice_at_once_runs_once`);
  orari che partivano subito dopo una modifica del cron o una ripresa dalla pausa (→
  `changing_a_schedule_or_resuming_from_pause_does_not_start_missed_runs`); modulo delle impostazioni
  che perdeva le modifiche a ogni `bots-changed`; Approva di una proposta sul thread principale (ora
  `resolve_attention` è asincrono); id dei compiti dal modello non validati (ora solo UUID); pausa,
  archivio ed elimina non fermavano un turno di chat del bot; giri accodati per compiti già chiusi;
  modalità non supportate non disattivate nel modulo.
- **T5, controllo di sicurezza automatico dopo il commit** (corretto): `cortex_project_status`
  portava il diff delle Sessioni anche dei progetti non abilitati (ora solo titoli e stati; il diff con
  `cortex_read_session_diff`, sui progetti abilitati); un bot in «Chiedi» poteva passare compiti a uno
  in «Accesso completo», a bot abilitati su progetti non suoi e su progetti non suoi; l'Attenzione di
  una proposta mostrava solo i primi 80 caratteri del testo che Approva manda (ora il dettaglio ha
  tutti gli argomenti) (→ `task_handoff_does_not_widen_permissions`); la «Pausa bot» globale
  fermava solo gli orari (ora anche compiti ed esiti, → `global_pause_stops_automatic_runs`);
  una chat con Bash in un worktree contava come «non scrive nella principale» anche se Bash ne esce
  (ora una chat con Bash conta come principale ovunque sia); la cartella del turno di ripiego in
  `$TMPDIR` non controllava di chi fosse (ora niente link simbolici, `chmod 0700` riuscito e riletto,
  altrimenti il turno non parte → `turn_folder_only_for_the_user`). Rilievo ripetuto e già
  noto: `Read` senza percorso nei turni (vedi sopra, da verificare col CLI vero). Rilievo non
  accolto, da decidere: in «Accetta modifiche» `cortex_start_session` parte senza proposta, come
  vuole la matrice §6.2; l'agente della Sessione ha però i permessi di una Sessione (T2), Bash
  compreso, che dal worktree può uscire. Se va stretto, la Sessione lanciata da un bot dovrebbe
  diventare una proposta fuori da «Accesso completo», o partire con un profilo senza Bash. Nella stessa verifica una corsa vera: «Ferma» arrivato mentre il processo
  partiva ancora andava perso (ora si ricorda e ferma il processo appena c'è; lo mostrava, sotto
  carico, `queue_per_project_and_one_turn_per_bot`).

## Names kept for compatibility

Italian names that stay because they are on disk, shared with the Swift app or read back:

- **Files and folders**: `registro/` (bot log), `istruzioni/`, `consegne` (pipeline handoffs),
  `.stato.json`, `impostazioni.json`, `proposte.json`, `proposta.json`, `memoria-in-attesa.json`,
  `tauri-scrittura.json`; the duplicate bot slug `-copia`; the worktree slug fallback `sessione`.
- **Stored codes**: notary kinds `giro`, `passo`, `cancello`, `sfida`, `domanda`, `dove` and verdicts
  `accettata`, `respinta`; lock kinds `terminale`, `sessione`; permission grants
  `Server MCP del progetto` and `Modifica` in `PermissionNotice.added`; the default chat title
  `Nuova conversazione` (Swift writes it); Attention source ids `<bot>:giro`, `<bot>:compatta`,
  `<session>:unita`, `compito:<id>`, `esito:<id>`; executors stored in old run records (`tu`,
  `agente …`).
- **Shared with Swift**: the Session agent log markers `avvio`, `cartella`, `fine:` and `durata`
  (with the decimal comma): `AgentProcess.swift` parses `avvio`.
- **Formats read back**: `questions.md` keys `- blocca:`, `- risposta:`, `- risposta il:` and its
  preamble (written as before; the parser also accepts `blocks`, `answer`, `answered at`); the SOUL.md
  section «Regole dalla chat» (new files get «Rules from the chat», both are read); bot log fields
  (now written in English, the «Recent runs» reader accepts the Italian ones of old logs); MCP tool
  arguments (`reason`, `text`, `result` advertised, `motivo`, `testo`, `esito` still accepted); a
  chat title ending in «(copia)» counts as a copy like «(copy)»; the bot `SOUL.md` placeholder
  `{nome}` next to `{name}`; the «SFIDA:» challenge marker next to «CHALLENGE:».
- **Command-line flags**: `--verifica-dati` and every `scripts/passaggio-dati.sh` flag (`--esegui`,
  `--abilita`, `--disabilita`, `--ripristina`, `--dati`, `--backup-in`, `--accetta-avvisi`): unchanged,
  no English aliases (optional in the spec; not added, so nothing to test twice).
- **Internal names** never shown: thread names (`pty-lettura`, `osservatore-dati`, …), the MCP turn
  file prefix `turno-`, the pipeline node id fallback `passo`, the Agents mapping's `leggi-con-l-ai`.
- **Scripts and environment** (T13b): `scripts/passaggio-dati.sh` (name, flags above),
  `PASSAGGIO_SOLO_TMP`, `PASSAGGIO_PS_FILE`, the aside folder `.prima-del-ripristino-<stamp>`, the
  report `<backup>.verifica.json`, the unreadable-file suffix `.illeggibile-<date>`; the smoke mode
  `riposo` (alias of `idle`); the Swift fixture generators' subcommands `scrivi` and `leggi`.
- **Test file names**: `passaggio.rs`, `t8_andata_ritorno.rs`, `t9_plugin_locali.rs`,
  `t10a_chat_terminale.rs`, `t10b_terminale_tema.rs`, `t11_ripresa.rs` (and the `passaggio` module):
  the scripts, the specs and this README point to them by name; their functions are English.
- **Fake CLI and fixture data**: the fake Claude's outputs (`claude-finto pronto> `, `Consegna di
  <node>: fatto.`, `Permesso? (finto)`, `--fine--`) and the Italian prompt markers it still accepts;
  fixture contents (chat titles, notes, agent descriptions, Markdown) are user data, not code, and
  test assertion messages are left as they are (see «Deviations from the T13b spec»).
- **How the check knows them**: `scripts/check-english.mjs` skips code spans in backticks (a comment
  names a stored value as `` `istruzioni/` ``), `--flags`, string literals and heredoc fixture data;
  the few bare names it must allow are in `ALLOW` and `ALLOW_PHRASES` at the top of the file.

## Deviations from the T13b spec

- **Test assertion messages stay Italian** (about 150 in `src-tauri/tests`: the third argument of
  `assert!`, `expect(…)`, `panic!`, the labels of `eventually(…)`): the spec lists comments,
  identifiers, test names and script messages; these are strings, a separate sweep (proposed for a
  later round). Fixture data stays Italian on purpose.
- **The check is a node script** (`scripts/check-english.mjs`) wrapped by `scripts/check-english.sh`,
  not `rg`: a regex cannot tell a comment from a string literal, a heredoc or a `${#var}`; the
  script lexes Rust, TS, shell, TOML, HTML and Swift comments. It also checks Rust function names,
  vitest titles and script messages (`echo`, `print`, `printf`, `say`, `die`, `fail`, `note`, `ok`).
  Heuristic: accented Italian letters, elisions («l'…») and a list of common Italian words that are not
  English words; it can miss an Italian sentence made only of words outside the list.
- **Italian test file names kept** (see «Names kept for compatibility»): renaming them is cheap but
  would break every pointer in specs, prompts and old round notes.
- **Two strings changed** besides comments and names, both invisible: `Owner::label()` returned
  `"tu"` (no caller; now `"you"`, like every other place), and the `english_errors.rs` allowlist gains
  the notary kind and verdict values, now literals in `#[serde(rename)]`.
- **`smoke-t8.sh`** greps the new English messages of `passaggio-dati.sh` (same checks).
- No new dependency (npm or cargo).

## Deviations from the T13a spec

- **One-off sentences are translated in place**, not moved to `labels.ts`: the catalog holds the
  navigation and the labels used in more than one place (as in T9); a sentence used once stays next to
  its component. The «no Italian on screen» check covers both.
- **The allowlist is derived, not hand-written**: `src/test/fixtureData.ts` takes every string
  literal of the test files (test titles excluded) and every string of `ipc-samples/`. A UI string
  that still appeared, in Italian, as a literal in a test would be allowed; none does (`src/` was also
  scanned for Italian literals, and the remaining ones are stored codes, data or smoke diagnostics).
- **`ipc-samples/`**: the texts that Cortex generates (errors, warnings, Attention titles, states,
  template texts, `whereNow`) are English; user data (agent descriptions, chat messages, file
  contents, pipeline names) and the notary entries of the sample run stay as they are: those entries
  are hash-chained, so changing them would break `verify` (as it would for a real old run).
- **Rust test of criterion 2** (`tests/english_errors.rs`): a scan of every string literal in
  `src-tauri/src` outside `#[cfg(test)]` (with the kept names above as the only exceptions), a check
  that each `CortexError` variant is constructed in those sources, and real errors built through the
  code (read-only reasons, I/O, project not found, empty name). Not every variant can be produced
  from a test without a running app (e.g. `SessionBusy`, `AgentLimit`): the literal scan covers them.
- **Prompts** sent to Claude and the other agents are English (bot system prompt, pipeline step
  prompts, «Read with AI», chat summary); the bot is told to answer in the user's language instead of
  always in Italian. The fake Claude accepts both the old and the new prompt markers.
- **Left for T13b** (as the spec says): code comments, script messages (`passaggio-dati.sh`, the
  smoke scripts' own output), smoke mode names and the diagnostics of the frontend smoke runners.
  The smoke scripts whose checks read UI text were updated (`smoke-t5.sh`, `smoke-t6.sh`,
  `smoke-t7.sh`, `smoke-t9.sh`); `smoke-t8.sh` still matches the Italian message of
  `passaggio-dati.sh`, unchanged.
- **Seen while verifying**: a fake Claude started by `cargo test` (prompt «scrivi», in
  `/tmp/cortex-tauri-test-*`) was still alive half an hour later, and `smoke-t10a.sh` counts every
  fake process on the machine, so it failed until that orphan was stopped. Not caused by T13a; noted
  in «Noti».
- No new dependency (npm or cargo).

## Deviations from the T12 spec

- **«Continue in terminal» stays `User`**, not `Chat{id}`: it is your click, and the terminal's title
  already is the chat's title, so «from chat "X"» under «X» would be the parent = child repetition T9
  forbids. Nothing in the app starts work *from* a chat today; `Chat{id}` keeps its label and link.
- **«Bot notified»** is the existing channel: the decided proposal (status and outcome) is in the
  bot's state summary at its next turn («Session started: <id>» or «Rejected by the user: no Session
  was started.»). No extra bot turn is launched on Approve/Reject (it would run Claude for a notice).
- **Pipeline names** are resolved only while the run is live (the engine knows the run); after it
  ends a recent bot step says «by a pipeline». A schedule's name is its cron as a time when it is one.
- **Grouping** has a fifth group, «Other» (chat, terminal, agent starters), shown only when present.
- **Session titles in «Running»** are now «<title> · <agent>» (was «<agent> · <title>»), like
  terminals («T10 review · Claude Code»).
- **The Attention buttons stayed «Approva»/«Rifiuta»** (existing strings, translated in T13a); the new
  proposal title and detail are English. The «Accept edits» help text changed (no longer «starts
  Sessions») and is therefore English.
- No new dependency (npm or cargo).

## Scostamenti dalla spec T11

- **`liveTerminals` comprende anche le shell**, non solo gli agenti: l'interruttore dice «terminali», e
  una shell lasciata viva è un terminale vivo. Il tetto di T10a conta solo gli agenti (le shell non vi
  rientrano, come in T10a); la shell riparte nella cartella di prima, senza la storia dei comandi.
- **Il percorso della cartella dati, «Mostra nel Finder» e la riga gialla stanno in Impostazioni ›
  Dati**: non c'è un tab «Generali».
- **Un crash** (niente `RunEvent::Exit`) non segna `restart` né scrive `liveTerminals`: al riavvio quei
  terminali risultano «terminato» (il PTY è morto col processo), e l'interruttore non li riapre. Il
  resto dello stato è quello dell'ultima scrittura (al più 500 ms prima).
- **Terminale salvato chiuso**: tab Terminale con l'elenco, e il terminale selezionato è il primo
  dell'elenco (comportamento di sempre del riquadro), non nessuno.
- **Il progetto iniziale conta come «aperto»**: con l'interruttore acceso, i suoi terminali ripartono
  subito all'avvio (è il progetto che stai aprendo); quelli degli altri progetti solo quando li apri.
- **Il passo zero non è verificabile qui**: la ripresa con `--resume` usa gli esiti di T10a (punto 3);
  la verifica in più per le sessioni nate nella TUI è nella nota T11 di «Passo zero (da verificare a
  mano)».
- Nessuna nuova dipendenza (né npm né cargo): finestra e schermi con l'API di Tauri.

## Scostamenti dalla spec T10b

- **Passo zero, punti 5 e 6, non verificati** (vincolo del round): punto 5 acceso **come dice la
  documentazione** (`THEME_VIA_SETTINGS = true`), punto 6 **col ripiego** (`THEME_PLUGIN_DIR = false`,
  formato del plugin in `theme.rs` dedotto, non verificato). Rischio del punto 5 a `true`: se il CLI
  rifiutasse `theme` nel file `--settings`, o lo memorizzasse in `~/.claude`, il terminale Claude ne
  risentirebbe finché la costante non passa a `false` (o l'interruttore «Claude usa i colori del tema»
  non si spegne, che fa lo stesso senza ricostruire).
- **Il plugin del tema (punto 6) si scrive nella cartella dati** (`<data>/claude-theme/`), non nel
  bundle: per la stessa ragione di `cortex-hook` (le risorse non ci sono in `--no-bundle` né in
  `cargo test`), e così porta i colori dell'accento del tema corrente. Mai sotto `HOME`.
- **Nero e bianco sui temi scuri**: la spec dice nero = inchiostro, bianco = superficie. Vale sui temi
  chiari; sui temi scuri sono scambiati (il nero è il più scuro dei due), altrimenti il «bianco» dei
  programmi coinciderebbe con lo sfondo e il «nero» sarebbe chiaro. Esente dal contrasto resta quello
  col colore dello sfondo.
- **Giallo, blu e ciano dei temi incorporati** scelti nel codice (`BUILT_IN_BASE`) sulla tavolozza del
  CSS, che non ha quei colori; per SacredSpace toni spenti (rosso, verde, giallo, blu, ciano), come il
  resto del tema.
- **Il ripiego `❯ ` si spegne a ogni invio senza righe nuove**, non solo al primo: il criterio 4 chiede il
  primo `UserPromptSubmit`, ed è quello che spegne (il ripiego non si riaccende).
- **Smoke con un'istanza xterm non montata**: a finestra nascosta il renderer non serve, e il parser, i
  marcatori e le decorazioni (che contano lo smoke) sono gli stessi della vista.
- **bash**: l'integrazione passa da `--init-file`, che salta i file di login; lo script li carica lui
  (`/etc/profile`, poi il primo fra `~/.bash_profile`, `~/.bash_login`, `~/.profile`). Con una trap
  `DEBUG` già impostata dall'utente: niente segni (non la si sovrascrive).
- **Il controllo di HOME nei test Rust avviene prima di chiudere la shell**: uscendo, `/etc/zshrc` di
  macOS scrive `.zsh_history` in HOME; non è Cortex. Lo smoke fa entrambi i controlli, col suo `.zshrc`
  che spegne `HISTFILE`.
- **Release**: non ricostruita (come T10a); si prova col binario di debug, righe di comando sopra.

## Scostamenti dalla spec T10a

- **Passo zero non verificato col CLI vero** (vincolo del round): i sei punti sono «da verificare» con i
  comandi in «Passo zero (da verificare a mano)». Esiti in uso: punti 1, 2 e 3 **come dice la documentazione** citata
  dalla spec (hook via `--settings`, che si sommano a quelli dell'utente; `--resume` interattivo di una
  sessione nata con `-p`), punto 4 **col ripiego** («Riparti con un riassunto»), punti 5 e 6 non usati
  (sono di T10b). Tutti si cambiano in `claude_session/compat.rs`. Rischio dei punti 1–2 lasciati a
  `true`: se `--settings` sostituisse gli hook invece di sommarli, nei soli terminali Claude aperti da
  Cortex i tuoi hook sarebbero spenti finché la costante non passa a `false`.
- **`continue_in_terminal` ha più argomenti** della firma della spec: `projectId` (come tutti i comandi
  dei terminali), `cols`/`rows` (il PTY parte con la griglia vera, come `open_terminal`) e `force?` (la
  conferma della cartella occupata, §3 ultimo punto). Comandi in più: `folder_check` (chi tiene la
  cartella, se è un repository, quanti file modificati: serve alle conferme prima di aprire) e
  `chat_to_new_session`; evento in più `agent-paused` (l'avviso «Messo in pausa … · Riapri»).
- **Il file dei turni si rilegge a ogni giro del timer delle pause** (al più ogni 2 s, solo finché vive un
  terminale Claude con gli hook, e solo se è cresciuto: `metadata().len()`), non con un osservatore di
  file. È un file di Cortex e ne basta la dimensione; l'IPC resta senza polling. Con «mai» il giro
  continua solo per i permessi.
- **Durate corte nei test**: `TerminalConfig.idle_minute` (quanto vale un «minuto» delle impostazioni) e
  `limit_quiet` (i 60 s del tetto) iniettabili, invece di impostazioni in secondi nelle build di test.
- **Quattro hook** nel file `--settings` (la §1 ne nomina due, la §2 aggiunge `Notification` con
  `idle_prompt` e `permission_prompt`): uno stesso file per cattura e pausa.
- **I file del terminale (`hooks/<id>.json`, `terminal-turns/<id>.jsonl`) si tolgono a tratto chiuso**,
  dopo aver portato i turni nella chat (la spec non lo dice): così la cartella dati non cresce e un tratto
  riaperto non rilegge turni vecchi. `cortex-hook` resta.
- **L'Attenzione del permesso** usa il tipo `terminalBell` (urgente, testo «… chiede un permesso»):
  nessun tipo nuovo in `attentions.json`, che resta nel formato di Swift.
- **Etichette in sentence case** come vuole il glossario di T9: «Apri in una nuova sessione», «Usa una
  nuova sessione» (la spec scrive «Sessione» maiuscolo).
- **Riaprire un terminale legato** («Continua nel terminale» una seconda volta) riusa il record fermo più
  recente della chat invece di crearne uno nuovo: un terminale per chat in barra 2, un tratto nuovo a ogni
  apertura.
- **Personalizzato** conta come agente per pausa e tetto (come in T2 conta per il lock): è un agente nel
  PTY, e il tetto serve proprio a quelli.
- Il criterio 7 «una fixture in stile Swift si decodifica» è provato due volte: in Rust
  (`old_and_new_formats`, fixture `tests/fixtures/t10a/`) e con gli store Swift veri (smoke T8 passo 9).

## Scostamenti dalla spec T9

Secondo passaggio (§3, uniformità):

- **Nome della voce che apre la mappa: «Mappa»** (progetto e bot), non «Agenti»: è il figlio del tab
  «Agenti» e non può ripeterlo. Il tab resta «Agenti» come da glossario; «Mappa» è anche l'unica briciola
  sotto il tab (ritorno), perché ogni pagina degli Agenti oggi sta un livello sotto la Mappa: le
  briciole non ripetono il nome della pagina, che sta nell'`h1`.
- **Briciole dei file**: partono dalla cartella del progetto (il nome del progetto), che è la radice
  dell'albero, non un livello di navigazione: nessun «file» che ripeta il tab.
- **`h1` delle Impostazioni del bot** = nome del bot (prima «Impostazioni di X», che ripeteva il tab).
- **Titolo predefinito delle chat**: su disco resta «Nuova conversazione» (formato Swift, non si
  tocca); l'interfaccia lo mostra «Nuova chat» (`chatTitle`), anche in barra 2 e nel campo Rinomina.
- **Sentence case anche fuori dalla navigazione**: i titoletti in maiuscoletto del riquadro (Passi,
  Modifiche, Aspettano te, menu della chat…) sono passati in sentence case per coerenza; resta in
  maiuscolo solo il badge «Urgente».
- **Glossario, oltre la tabella minima**: «Sezioni del progetto/bot» (prima «Sezione …») per i tablist
  della barra 2, «Marketplace configurati», «In corso: N» come `aria-label` della voce di barra 1. Il test
  confronta le voci di navigazione con le costanti, i modelli delle etichette composte e i dati della
  fixture (nomi, titoli); le schede della mappa («Agenti», «Comandi»…) sono `h2` di contenuto e restano
  fuori dal controllo (vedi `UI.md`).

Primo passaggio (tabelle, origine e luogo):

- **L'estensione Table di `@lezer/markdown` era già attiva**: `markdownLanguage` di
  `@codemirror/lang-markdown` include GFM (tabelle comprese). Mancava solo il disegno: ora un widget a
  blocco in un campo di stato (un ViewPlugin non può sostituire più righe). Le celle passano dal parser
  della chat (`chat/blocks.ts`), così chat e note leggono le tabelle allo stesso modo.
- **Restano testo grezzo** (non sono un renderer Markdown, e così restano): Attenzioni, anteprima di
  SOUL.md/MEMORY.md e versioni di SOUL, specifica della pipeline (`spec.md` nella pagina), messaggi
  scritti dall'utente in chat. Se un giorno si rendono, si usa `FinishedText`.
- **Tabelle in note dentro citazioni o elenchi** restano righe di testo in Live/Lettura (il prefisso `>`
  o il rientro sta su ogni riga). **Chat più tollerante delle note**: in chat una tabella attaccata a un
  paragrafo sopra (senza riga vuota) o con un numero di colonne diverso fra intestazione e allineamento è
  ancora una tabella; nelle note decide `@lezer/markdown` (GFM rigido) e lì resta testo. Le celle con
  HTML si vedono come testo.
- **Parser tollerante**: le colonne sono quelle dell'intestazione (righe corte allungate, lunghe
  tagliate), basta una riga di allineamento minima (`-|-`); un `---` senza `|` resta una riga
  orizzontale e `titolo | x` + `---` un paragrafo.
- **`Location::Missing`** in più rispetto ai due valori della spec: un plugin abilitato i cui file non
  ci sono non è né locale né remoto. **Smoke**: modalità `t9` invece di una chat con tabella dal vivo
  (la tabella si prova nella nota; la chat è coperta dai test vitest, finito e in streaming).
- **Release**: costruita in `target/release-t9/` perché il bundle in `target/release/` era aperto.
- La **memoria** di un agente di plugin (`memory: project`) si cerca nel progetto, come per gli altri;
  `memory: user` resta non letta.

## Scostamenti dalla spec T8

- **Installazione non fatta** e **dati veri non toccati** (decisione di Francesco per questo round): la
  spec chiede l'installazione in `~/Applications` «con l'ok di Francesco»; qui ci sono solo i passi da
  approvare (sopra, «Passaggio ai dati veri»). Per lo stesso motivo la checklist non è «firmata»: è
  pronta per la firma, con le prove a mano elencate in fondo a `PARITA.md`.
- **Parità non chiusa del tutto**: mancano i wikilink sotto le note (Swift li elenca e li apre); i
  server MCP stanno nella mappa Agenti invece che nell'elenco della Knowledge. Detto in `PARITA.md`.
- L'interruttore «Scrivi sui dati reali» **non si accende dall'app**: solo dallo script (che rifà il
  backup e la verifica ogni volta). Dall'app si spegne (sola lettura subito, lock rilasciato). Comandi
  IPC `real_data_status` e `disable_real_data_writing`; campione `ipc-samples/real-data-status.json`.
- Comando in più nel binario: `--verifica-dati <cartella>` (rapporto JSON, uscita 0/1/2), usato dallo
  script con il binario del bundle; modalità `CORTEX_SMOKE=riposo` per la RAM.
- Avvio misurato a finestra nascosta e fino al primo disegno nel DOM (non «dal click»): un clic vero
  sul Finder aprirebbe una finestra sullo schermo di Francesco.
- Avvio a freddo: < 1 s a regime (~285 ms), ma il primo avvio di un binario appena costruito è arrivato
  una volta a 1,17 s (vedi le misure). Da riprovare dopo l'installazione, al primo avvio vero.

## Scostamenti dalla spec T7

- In una pipeline con passi `edit` ogni cancello COMMAND chiede prima il sì di una persona (la spec dice
  solo «passa se esce 0»): senza, un agente con Edit/Write potrebbe far eseguire codice suo riscrivendo lo
  script. `start_run` prende `expectedHash` (l'impronta confermata).
- Comandi in più: `validate_pipeline` (la proposta modificata a mano si rivalida prima di Accetta) e
  `load_run` (un giro passato). `load_run` e `verify_notary` prendono anche `projectId`/`pipelineId`
  (il giro sta dentro la cartella della pipeline).
- Le consegne di ogni passo stanno in `runs/<giro>/consegne/<nodo>.md`, l'uscita dei COMMAND in
  `runs/<giro>/<cancello>.log`.
- Nessuna posizione nel file: la lavagna calcola colonne (cammino di consegne più lungo) e righe
  (vicino a chi consegna).
- Il notaio è sempre Cortex (nessun agente notaio da configurare): il registro c'è per ogni giro.
- Le «richieste» accettate/respinte del notaio sono le decisioni dei cancelli, le domande chiuse e le
  sfide (`verdict` sulle voci `cancello`).
- Il worktree del giro è una Sessione di T2 (stessa revisione, Approva, Scarta) invece di un worktree a
  parte.
- La «Fonderia» esiste solo come dati di prova (`src-tauri/tests/fixtures/pipelines/fonderia/`), copiata
  dagli smoke in `/tmp`.

## Scostamenti dalla spec T6

- La scheda Agenti è un riquadro del progetto (accanto a Chat, Terminale, File) e del bot; la barra 2 ›
  Agenti ha in cima l'ingresso alla mappa (conteggi e primi 6 agenti), sopra In esecuzione/Sessioni/
  Terminali di T2.
- `plugin_action` prende anche `expectedHash` (facoltativo) per il controllo di conflitto su
  `settings.json`; comando in più `probe_mcp` per la prova di connessione (spec: «solo su richiesta»).
- Aggiorna non c'è: i plugin del repo sono già all'ultima versione, quelli remoti richiedono la rete.
  Installa/Rimuovi agiscono solo su `enabledPlugins` del progetto, niente download.
- Oltre a quanto chiede la spec: MCP di Cursor, Qwen, Gemini e Codex; comandi di Cursor, Qwen, Gemini;
  istruzioni `CLAUDE.local.md`, `.claude/CLAUDE.md`, `.cursorrules`; per i bot anche SOUL.md, MEMORY.md,
  `istruzioni/`. «Usato da» guarda anche Sessioni e altri agenti.
- I giri finiti del registro di T3 sono in memoria (gli ultimi 200): dopo un riavvio i Giri recenti
  vengono solo da Sessioni e registro dei bot.

## Scostamenti dalla spec T5

- Defaults confermati da Francesco: memoria «propone e approvo io», bot in `<data>/bots/<slug>/`.
- Registro dei giri in `registro/<giorno>-<runId>.md` (Markdown leggibile dalla scheda File) invece
  di `runs/<id>.log`; orari dentro `triggers.schedules` di `bot.json`; «Pausa bot» globale in
  `bots/impostazioni.json`; coda per progetto in `project-settings.json`.
- `cortex_handoff` più stretto della spec (che ha `allowedHandoffTo: ["*"]` senza altri limiti):
  niente compiti verso bot con permessi più ampi o con progetti in più, né su progetti non abilitati
  per chi li passa. «Pausa bot» ferma anche compiti ed esiti (la spec dice le pianificazioni).
- Strumento in più `cortex_merge_session` (per «Approva per me»: il merge di una Sessione lanciata dal
  bot), con un'Attenzione informativa sul merge fatto.
- `cortex_read_chat` e `cortex_read_session_diff` solo sui progetti abilitati; `--add-dir` solo per i
  progetti abilitati.
- Le chat col bot non passano da budget e coda per progetto (sono tue, a schermo), ma un bot fa un
  turno alla volta: scrivergli mentre lavora dà «sta già lavorando, riprova quando ha finito».
- Una proposta senza strumento (`cortex_propose` a parole) approvata si registra soltanto: il bot la
  vede nel riassunto dello stato al giro dopo.
- Attenzioni in più: `botFailed` (giro non riuscito, budget esaurito, piattaforma da verificare) e il
  campo `quiet` per «Disturba: solo urgenti / riepilogo». Non c'è ancora un riepilogo giornaliero
  vero: le Attenzioni silenziose stanno in «Non disturbano».
- Compattare MEMORY.md: un'Attenzione con Apri (il file si accorcia a mano); nessuna compattazione
  automatica.
- Un terminale aperto dal bot (`cortex_open_terminal`) non ha una vista attaccata: compare
  nell'elenco del progetto e si apre con Riapri.
- Risveglio dal sonno senza API di sistema: timer al più di 15 minuti e sveglia al ritorno della
  finestra in primo piano. Ora legale provata solo con fusi fissi (niente `chrono-tz`): una scadenza
  in un'ora che non esiste passa alla prima ora valida dopo.
- «Descrivilo a parole» prepara la bozza con regole semplici (parole chiave → simbolo, gruppo, SOUL di
  partenza), senza chiamare un modello: niente rete né `claude` dall'app per una bozza.
- Gli smoke T0–T4 restano verdi; con `CORTEX_SMOKE` diverso da `bot` lo scheduler dei bot non parte.

## Scostamenti dalla spec T4

- Comandi in più: `file_status` (c'è? che impronta ha? per decidere fra ricarica e conflitto senza
  rileggere tutto il file), `smoke_files_*` (solo debug). `write_note` riceve anche `format` (codifica,
  BOM, a capo da conservare) e restituisce `WriteOutcome { status: saved | unchanged | conflict |
  missing, hash, mtime, encoding, bom }`. `create_note` riceve anche `title` e `body`: i template
  stanno nel WebView (`themes/templates.ts`, come chiede la spec), Rust riceve il testo; `templateId`
  resta nella firma ma non serve a Rust. `quick_open` ha un `limit` facoltativo. `rename_path` riceve il
  nuovo nome (l'estensione resta) e restituisce il nuovo percorso.
- Evento `files-changed` con `moved` (note aperte seguite fuori da Cortex) e `rescan` oltre a `paths`.
- **@file**: l'app Swift non lo ha; il file scelto entra nel messaggio come percorso relativo tra
  backtick (`` `note/idee.md` ``), come chiede il prompt. I percorsi tra backtick che sono file del
  progetto, nelle risposte, diventano pulsanti che aprono il file accanto alla chat.
- La scheda File sta sia nel riquadro (Chat · Terminale · **File**) sia nella barra 2 (albero compatto):
  un clic nella barra 2 apre il file nel riquadro.
- Codice: evidenziazione leggera a espressioni regolari (commenti, stringhe, numeri, parole chiave),
  solo sulle righe visibili, senza grammatiche per linguaggio: dipendenze in meno per una vista che
  non modifica. Immagini: nessuna anteprima in v1 («file binario»), come per gli altri binari.
- Una nota rinominata o spostata segue il nuovo percorso con il suo testo (anche non salvato), ma
  l'editor si ricrea: annulla/ripeti ricominciano da lì.
- Recenti e cartelle aperte sono in memoria (per sessione), non su disco.
- **Uscita** (⌘Q o chiusura della finestra, solo con la cartella scrivibile e fuori dagli smoke): Rust
  trattiene la chiusura, emette `flush-files`, il WebView salva le note modificate (`flushAll`) e,
  per quelle che non si possono salvare (conflitto, file sparito, errore), scrive una copia di
  recupero «Nome (copia).md» accanto alla nota o nella radice del progetto, come
  `NoteDocument.close` di Swift; poi `files_flushed` e si chiude (al massimo 2 s di attesa). Cambiando
  nota, invece, una nota non salvabile resta in memoria col suo banner (Swift scrive subito la copia);
  la copia di recupero si scrive in UTF-8 (Swift nella codifica della nota). Non verificato dal vivo
  con ⌘Q (lo smoke esce senza passare di qui): provato dai test `flushAll` e dal codice.
- Primo fotogramma misurato nel WebView di prova a finestra nascosta (`CORTEX_SMOKE=files`); il bench
  vitest misura stato e montaggio di CodeMirror in jsdom (senza layout).

## Scostamenti dalla spec T3

- Comandi in più: `set_focus` (che cosa è a schermo: senza, Rust non sa se un terminale o una chat
  sono davanti all'utente), `list_themes` (rielencare dopo un import), `smoke_attention_file` e
  `smoke_attention_report` (solo debug). Il tema di un progetto resta `set_project_theme` (T1).
- `get_app_settings`/`set_app_settings` raccolgono tutte le sezioni in un `FullSettings`; il terminale
  passa anche da lì (oltre a `set_terminal_settings` di T2). WebGL resta in `tauri-settings.json`.
- L'archiviazione automatica delle chat è solo di Tauri (`chatAutoArchiveDays`): Swift non la ha.
- Urgenti: `chatFailed` e `sessionFailed`. Campanella, silenzio, permesso negato e Sessione pronta no
  (aspettano, non sono guasti). Sessione pronta ha solo Apri: si chiude approvando o scartando.
- «Apri» porta alla sorgente senza risolvere: la risolve tornare a schermo (terminale, chat) o la
  decisione (Sessione); «Ho visto» risolve sempre.
- Il raggruppamento per bot (da T5 con i nomi dei bot); `pipelineGate` e `Starter` `agent` sono
  pronti ma nessuna sorgente li crea ancora (T7).
- Il tema personalizzato si traduce nelle variabili CSS di Cortex: tipografia per stile (`title`, `h1`…)
  e spaziature non si applicano una per una, solo famiglia del carattere e raggi.

## Scostamenti dalla spec T2

- `open_terminal` riceve anche `cols`, `rows` (la griglia vera della vista: il programma parte già
  della dimensione giusta, come vuole il renderer di Claude) e `force` (conferma del lock); restituisce
  il `TerminalInfo` intero. `reopen_terminal` riceve gli stessi argomenti e un nuovo Channel.
- Comandi in più: `terminal_settings`/`set_terminal_settings` (Impostazioni › Terminale),
  `attach_session_log` (riaprire il riquadro di una Sessione), `stop_session` («Ferma l'agente»),
  `smoke_terminal_report`/`smoke_session_report` (solo debug). Evento in più `terminals-changed`.
- `TERM_PROGRAM=Cortex` come chiede la spec (Swift non lo imposta).
- Lo slug non traslittera le scritture non latine (Swift usa `applyingTransform(.toLatin)`): un titolo
  in cirillico o in cinese dà `sessione` (lo stesso ripiego di Swift per uno slug vuoto).
- `ByteRoundTripTests` non si porta: prova i byte di SwiftTerm, che qui non c'è; il suo equivalente
  è `pty_4_byte_character_split_between_two_reads`.
- La scheda iniziale del riquadro (Chat) non è ancora modificabile: l'impostazione arriva con le
  Impostazioni complete.
- Renderer del terminale e di Claude salvati in `tauri-settings.json` (nell'app Swift non ci sono:
  vengono dalla spec, §T2 e bot §12.5).

## Scostamenti dalla spec T1

- Comandi in più: `retry_turn` (azione «Riprova» degli errori), `continue_waiting` («Attendi»),
  `dismiss_notice` («Rimanda» persistito), `notice_suggestions` (la regola proposta, calcolata in
  Rust come Swift), `list_workspaces` (menu del piè), `smoke_chat_report` (solo debug).
- `allow_denied` riceve anche `noticeId` (quale riquadro), `confirmMainFolderWrite` e un
  `PermissionGrant` (`rule` / `projectServers` / `editMode`) al posto di `PermissionRule`;
  restituisce l'id del turno rilanciato o `null`.
- `ChatEvent`: `TurnStarted` ha anche `chatId`, `lockOwner`, `userMessageId`; `TextDelta` ha `replace`
  (il blocco completo sostituisce i delta); `ToolStarted`/`ToolFinished`/`PermissionDenied`/`Failed`
  hanno `messageId` (il messaggio a cui appartengono); `PermissionDenied` porta il riquadro intero
  (`notice`); `Stalled { seconds }`.
- Evento in più `readonly-changed`; `BootInfo.smokeMode`; `FailureKind` in più rispetto a Swift:
  `malformedOutput`, `network` (con suggerimento proprio).
- Watcher in `watcher.rs` (non dentro `projects.rs`), cancello delle scritture in `gate.rs`.
- Al primo disegno la radice non ha ancora gli attributi del tema (vale il chiaro di `:root`): un
  istante, con il tema scuro si vede un lampo.
