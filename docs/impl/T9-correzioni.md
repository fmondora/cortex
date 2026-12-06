# T9: tabelle Markdown e origine degli agenti

*Spec di correzione, rev. 1, 6/12/2026. Regole comuni: `00-regole-comuni.md`. Segnalazioni di Francesco (t88u).*

## Obiettivo

Due correzioni, nessuna funzione nuova:

1. Le tabelle GitHub Flavored Markdown si vedono come tabelle, in ogni punto in cui si rende Markdown.
2. Origine e luogo di esecuzione di un agente sono due cose distinte: un agente «da marketplace» installato sul disco è **locale**, non «remoto». La rigenerazione della pipeline li include e li usa senza avvisi spuri.

## 1. Tabelle Markdown

### Causa (accertata sul codice di T8)

Non manca un sanitizer che le toglie. Il renderer **non le riconosce**:

- Chat (e ogni altro testo che passa da lì): parser proprio in `tauri/src/chat/blocks.ts`. I tipi di blocco sono paragrafo, titolo, codice, elenco, citazione, riga. Una tabella GFM diventa un paragrafo con i `|`. `Markdown.tsx` non ha un caso `table`. Nessuno stile CSS per `table`/`th`/`td`.
- Note in Live e Lettura (`tauri/src/files/live.ts`, stesso editor per il file accanto alla chat): decorazioni di CodeMirror per titoli, grassetto, corsivo, link, citazioni, recinzioni, riga. Niente per le tabelle GFM (va attivato anche l'estensione Table di `@lezer/markdown` / `@codemirror/lang-markdown`, oggi assente). In Sorgente i `|` restano visibili, com'è giusto.
- Attenzioni, anteprima SOUL/MEMORY, specifica della pipeline: oggi sono testo grezzo (`<pre>` o `whitespace-pre-wrap`), non un renderer Markdown. Se restano grezzi, documentalo nel README; se in uno di questi punti si decide di rendere Markdown, usano lo **stesso** parser/componente della chat, con le tabelle.

### Da fare

- Estendere il parser della chat con il blocco tabella GFM (riga di intestazione, riga di allineamento `:---`, righe di celle; allineamento sinistra/centro/destra). `BlockView` lo disegna come `<table>`. Stili nel foglio dei temi: bordi, celle, intestazione, scorrimento orizzontale, niente overflow del riquadro.
- Note Live/Lettura: tabelle GFM come tabella vera (widget o equivalente), non come righe di `|`. Sorgente invariato. File accanto alla chat = stesso editor.
- Streaming della chat: una tabella chiusa (riga vuota dopo) diventa un blocco; la coda aperta resta testo, come gli altri blocchi.
- Niente HTML grezzo dell'utente nelle celle: solo la formattazione in linea già prevista (`codice`, grassetto, corsivo, e i pulsanti `@file` dove già ci sono).

## 2. Origine e luogo di esecuzione

### Causa (accertata sul codice di T8)

`local` oggi significa «la cartella del plugin sta **nel repo**», non «gira su questo Mac»:

- `plugins.rs`: `local` / `local_dir` solo se `source` è un percorso dentro il progetto. Un plugin del marketplace con sorgente remota (git/url) ha `local: false` anche se i suoi file sono già sul disco.
- `AgenticPane.tsx`: il badge è `p.local ? 'nel repo' : 'remoto'`. Quindi «installato da marketplace, sul disco» viene etichettato **remoto**.
- `scan.rs` legge il contenuto solo di `enabled && local`: gli agenti dei plugin di marketplace **non entrano** nella mappa.
- `pipeline/run.rs` `agent_definitions` tiene solo `a.plugin.is_none()`: anche un agente di plugin già in mappa non ha definizione per i giri.
- T6 aveva come default di non leggere `~/.claude/…`. Resta vietato leggere `~/.claude/projects` e qualsiasi memoria/chat utente. Per gli **installati dei plugin**, Francesco chiede ora di considerarli locali se stanno sul disco.

### Modello

Due campi distinti, visibili in mappa, dettaglio, inventario e pipeline:

- **Origine:** `repo` (file del progetto) oppure `marketplace` (nome del marketplace, e plugin). Non è il luogo in cui gira.
- **Luogo:** `local` se i file dell'agente/plugin stanno su questo Mac e il processo parte qui; `remote` **solo** se gira davvero fuori (server MCP `http`/`sse`, agente cloud). Un plugin «da marketplace X» installato sul disco è `origine: marketplace X` e `luogo: local`.

### Da fare

- Classificare così plugin e agenti. Badge e testi: «nel repo», «da marketplace \<nome\>», e «remoto» solo per il luogo remoto. Niente avviso «Contenuto fuori dal progetto: non letto» su un plugin i cui file stanno sul disco e sono stati letti.
- Scansione: i plugin **abilitati nel progetto** i cui file sono sul disco vengono letti, anche se la sorgente del marketplace non è un percorso del repo. Percorsi ammessi, in quest'ordine: cartella dichiarata nel progetto; cache/installazione nota di Claude Code sotto `$HOME/.claude/plugins` (o il percorso documentato equivalente). **Solo quella cache dei plugin**, mai `~/.claude/projects`, mai altri file utente. Nei test e negli smoke: solo `HOME` finto in `/tmp`. Nessuna rete, nessun download.
- Inventario e «Leggi con l'AI»: gli agenti dei plugin installati ci sono, con origine marketplace e luogo locale. La proposta può usarli. Nessuna debolezza o badge «remoto» / «non trovato in questa cartella» per loro.
- Esecuzione: `agent_definitions` (e ogni altro filtro simile) include gli agenti dei plugin locali. Un giro di pipeline può farli partire col CLI finto nei test.

## Fuori scope

Wikilink (gap di T8). Editor grafico delle pipeline. Scaricare o aggiornare plugin dalla rete. Leggere memorie e progetti in `~/.claude/projects`. Installazione, dati veri, merge su `main`.

## Criteri di accettazione

1. **Tabelle in ogni renderer Markdown.** Un fixture con una tabella GFM di almeno tre righe e due colonne, più una cella con `codice` e allineamento a destra, viene resa come `<table>` (intestazione e celle giuste) in: messaggio di chat finito, messaggio in streaming dopo la chiusura del blocco, nota in Live, nota in Lettura, file aperto accanto alla chat. Test vitest per ciascuno. In Sorgente restano i `|`.
2. **Niente HTML iniettato.** Una cella che contiene `<script>` o tag HTML si vede come testo, non come DOM.
3. **Plugin di marketplace locale.** Fixture in `HOME` finto (`/tmp`): progetto con marketplace, plugin abilitato, file dell'agente nella cache/installazione finta (non nel repo). La mappa lo elenca; origine = marketplace (nome giusto); luogo = locale; nessun badge «remoto». Test Rust che fallisce se la scansione apre qualcosa fuori da progetto e cache dei plugin (symlink e `..` compresi), e che non legge un `projects` messo apposta sotto il HOME finto.
4. **Pipeline.** «Leggi con l'AI» (agente finto) include quell'agente nell'inventario e, se la proposta lo usa, la pipeline è valida, senza debolezze o nodi «non trovato» / «remoto». Un giro con il CLI finto esegue il passo di quell'agente.
5. **Smoke `CORTEX_SMOKE` (o script `smoke-t9.sh`).** HOME e dati solo in `/tmp`: chat o nota con tabella visibile nel DOM; mappa con l'agente del plugin `local` + origine marketplace; proposta di pipeline che lo contiene, senza «remoto». Uscita 0.
6. Gli smoke T0–T8 restano verdi. Verifica standard di `00-regole-comuni.md`.

## Rischi

- Confondere ancora origine e luogo: i test devono asserire tutti e due i campi, non un booleano solo.
- Allargare la lettura a `~/.claude` intero: solo la cache dei plugin, percorsi confinati, test che lo dimostrano.
- Tabelle GFM ambigue (elenco che contiene `|`): il parser è tollerante, i test coprono il caso canonico e uno leggermente storto (riga di allineamento minima).

## Release e processi

C'è già un'istanza Release aperta da Francesco (`Cortex Tauri.app`, dati in `/tmp/cortex-prova`). **Non chiuderla e non toccare i suoi processi.** Se `npm run tauri build` non può sovrascrivere quel bundle perché è in uso, costruisci in un'altra cartella (es. `src-tauri/target/release-t9/`) e documenta il percorso. Per provarla: nuova istanza, `CORTEX_DATA_DIR` nuovo in `/tmp`.

## 3. Uniformità dell'interfaccia (aggiunta t89u)

Francesco vede spesso etichette ripetute in cascata, in particolare **Chat › Chat**. Prima di toccare i testi, fai un inventario completo (e mettilo nel README o in un file di lavoro committato, «prima» e «dopo»).

### Inventario di partenza (letto sul codice di T8, da verificare e completare)

**Barra 1** (`Rail.tsx`): Attenzioni, In corso, Progetti, Bot, Tutti (N) / titolo «Tutti i bot (N)», + Nuovo bot, Impostazioni.

**Barra 2 progetto** (`Sidebar2.tsx`): titolo = nome del progetto; tab **File · Agenti · Chat**; sotto Chat: «Nuova chat», «Chat recenti», «Archiviate»; sotto Agenti: «In esecuzione», «Sessioni», «Terminali», ingresso mappa, Marketplace; riga Tema; sezione Bot.

**Barra 2 bot** (`BotSidebar.tsx`): stessi tab **File · Agenti · Chat**; in più «Impostazioni bot», Progetti abilitati, Tema. Ordine dei tab uguale alla barra 2 del progetto, **diverso** dal riquadro.

**Tab del riquadro, progetto** (`MainPane.tsx`): **Chat · Terminale · File · Agenti**, più «Sessione» / «Nuova sessione» se aperta.

**Tab del riquadro, bot** (`BotPane.tsx`): **Chat · File · Agenti · Impostazioni**.

**Titoli nel riquadro:**
- Chat: `<h1>{titolo della chat ?? 'Chat'}</h1>` — se non c'è titolo, il tab e il titolo dicono entrambi «Chat». La barra 2 è già sulla sezione Chat. È il caso Chat › Chat (e a volte Chat › Chat › Chat).
- File: `<h1>File</h1>` con il tab già «File».
- Agenti: briciole `[nome del progetto, 'Agenti', …]` con il tab già «Agenti» → Progetto › Agenti › Agenti, o comunque un «Agenti» di troppo.
- Pagine Attenzioni / In corso: un solo `h1`, a posto.
- «Nuova sessione»: `h1` uguale al tab.

**Sinonimi e maiuscole:**
- «Chat» ovunque nell'interfaccia, ma «Riprende la conversazione» nel foglio del bot; in Rust/TS il tipo si chiama `Conversation` (va bene nel codice, non in UI).
- «Sessione» (worktree di Cortex, da tenere) vs «sessione» di Claude («non trova la sessione») vs «questa sessione» dell'app aperta. Tre sensi, non sempre distinguibili.
- «In corso» (barra 1 e pagina) vs «In esecuzione» (barra 2) vs «In esecuzione ora» (striscia e Attenzioni, in maiuscoletto).
- «Impostazioni» vs «Impostazioni bot».
- «Marketplace» vs «Plugin e Marketplace».
- «Tutti i bot (N)» nel titolo, «Tutti (N)» visibile.
- Sezioni in maiuscoletto (`uppercase tracking`) mescolate a sentence case («Nuova chat», «Archiviate»).

**Icone:** `MessageSquare` per una chat in «Usato da»; altrove le chat in elenco non hanno la stessa icona. `Sparkles` e `WandSparkles` vicini (skill vs «Leggi con l'AI»). Da unificare solo dove rappresentano lo stesso concetto.

### Regole (da applicare ovunque)

1. **Un nome per concetto**, in un glossario centrale (es. `tauri/src/ui/labels.ts`, costanti TypeScript, non un sistema i18n completo). L'interfaccia importa da lì, non scrive le etichette di navigazione in chiaro. Un test fallisce se una stringa di navigazione (tab, voci della barra 1 e 2, briciole, `h1` di pagina, `aria-label` di quelle stesse regioni) non viene dal glossario, e se un'etichetta figlia è uguale a quella del padre (tab + titolo, briciola + tab, due livelli consecutivi).
2. **Un livello non ripete il nome del padre.** Se il tab è «Chat», il titolo è quello della chat, o «Nuova chat» / lo stato vuoto, mai di nuovo «Chat». Se il tab è «File» o «Agenti», niente `h1` o briciola con lo stesso nome. Le briciole partono dal livello sotto il tab.
3. **Stessa struttura della barra 2** per progetto e bot: stessi tab, stesso ordine, stesse sezioni di base; le sezioni in più del bot (progetti abilitati, impostazioni) vengono dopo, senza rinominare «Impostazioni» in «Impostazioni bot» se si è già nel bot (il contesto basta).
4. **Stesso ordine dei tab** nel riquadro e nella barra 2, saltando quelli che nella barra non ci sono (Terminale sta nel riquadro). Ordine unico: **Chat · Terminale · File · Agenti** (il bot salta Terminale e, nel riquadro, aggiunge Impostazioni in coda).
5. **Sentence case** per le voci di menu, i tab e i titoli di pagina: «Nuova chat», «In corso», non «NUOVA CHAT» né maiuscoletto sulle voci di navigazione. I nomi propri restano (SOUL, MEMORY, TeamSystem).
6. **Glossario minimo da rispettare** (salvo proposta migliore, documentata):

| Concetto | Etichetta unica | Non usare in UI |
|---|---|---|
| Conversazione con Claude o con un bot | Chat | Conversazione (in UI) |
| Worktree + agente di Cortex | Sessione | «sessione» minuscolo per questa cosa |
| Processo Claude sotto una chat | (in messaggi d'errore:) sessione di Claude | Sessione, da sola |
| Avvio corrente dell'app | questa apertura | «questa sessione» se crea ambiguità |
| Pagina / voce della barra 1 per ciò che gira | In corso | In esecuzione (come voce di menu) |
| Striscia di ciò che gira adesso | In esecuzione ora | — |
| Mappa del sistema agentico | Agenti | — |
| Cooperazione fra agenti | Pipeline | — |
| Bot di Cortex | Bot | — |
| Impostazioni (app o bot) | Impostazioni | Impostazioni bot |
| Elenco di tutti i bot | Tutti i bot | Tutti (da solo, se c'è spazio si può accorciare in barra 1, ma lo `aria-label` resta «Tutti i bot») |

### Criteri in più

7. Inventario «prima» e «dopo» nel README (o `tauri/UI.md`): ogni voce di navigazione, con il file. Il dopo non ha ripetizioni padre/figlio né sinonimi fuori glossario.
8. Test automatico del glossario e del «figlio ≠ padre» (criterio 1). I test esistenti sulle etichette (tab, «Nuova sessione», ecc.) si aggiornano alle nuove stringhe, senza indebolirli.
9. Lo smoke T9, se apre l'interfaccia, non deve mostrare un tab e un titolo identici visibili insieme.
