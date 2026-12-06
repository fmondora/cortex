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
