Sei nel repo Cortex (~/wip/personal/cortex), branch `ux-prototipo` (HEAD `20a48e2` o successivo su quel branch). Follow-up del prototipo in `prototype-ux/`: Francesco ha detto che **manca tutto il browse dei file**. Non ricominciare da zero. Non toccare le schermate che già funzionano (chat, lavori, bot, attenzioni, terminale come scheda o voce), se non per agganciarci i file.

Regole:
- NON toccare `Cortex/`, `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `~/Applications`, `~/Library/Application Support/Cortex`.
- NON aprire, elencare, leggere né copiare ~/wip/teamsystem/second-me né ~/.claude/projects.
- Niente sudo, niente subagent in background, niente chiavi o token.
- Contenuto dei file mock **interamente di fantasia**. I progetti restano solo etichette: cortex, gittana, finance. Non copiare file reali dal repo o da dischi dell'utente.
- Un commit sul branch `ux-prototipo`, messaggio in italiano. Non fare push. Non committare `node_modules` né `dist`.
- `npm run build` in `prototype-ux/` deve uscire 0. Non lasciare un server di sviluppo acceso (ce n'è già uno del tester su 127.0.0.1:5173: non ucciderlo, non occupare la porta 5173).

## Cosa aggiungere

Per ogni progetto, nella sidebar, una voce **File** accanto a Chat e Lavori.

**Scelta su Note:** valuta se fondere **Note** dentro **File** (più pulito: le note sono file `.md` nell'albero) oppure tenere Note come gruppo a parte. Vincolo: le note devono restare **facili da trovare**. Se le fondi, proponi un modo chiaro (es. filtro o cartella intelligente «Note» in cima all'albero, oppure chip «Solo markdown» nella vista File) e spiegalo nel README del prototipo e nel resoconto. Non far sparire le note esistenti: devono aprirsi ancora, dallo stesso editor arioso.

### Vista File (riquadro destro, una cosa sola, aria)

Albero stile Obsidian / VS Code, con cartelle e file finti:

- tipi: `.md`, codice (`.swift` e/o `.ts`), `.json`, e un paio di **immagini** (placeholder, niente file binari veri: un riquadro grigio con il nome basta).
- Almeno un progetto (es. cortex) con un albero credibile: qualche cartella annidata (`src/`, `docs/`, `assets/`), una dozzina di file, di cui uno **grande** (mock: tanti kB o «2 MB» in etichetta).
- Espandi / chiudi le cartelle con **animazione CSS breve** e fluida.
- **Filtro** per nome (campo in cima alla vista o all'albero), che restringe l'albero in tempo reale.
- **Tastiera:** frecce su/giù per muoversi, destra/sinistra per aprire/chiudere una cartella, Invio per aprire il file. Il focus deve essere visibile.
- **⌘P** (e **Ctrl+P**): palette «apri veloce» fuzzy su tutti i file del progetto. Esc chiude. Invio apre. Aria, non un dialog pesante.
- **Breadcrumb** del file o della cartella aperti.
- **Recenti:** un elenco breve dei file appena aperti, nella vista File (in cima o in un lato discreto).

### Apertura a tutta larghezza a destra

- **`.md`:** lo stesso editor arioso già usato per le Note (Lettura/Modifica, ~720px, interlinea generosa).
- **Codice e json:** vista in **sola lettura** con evidenziazione della sintassi. Usa una libreria **leggera** (es. un highlighter piccolo, non Monaco e non CodeMirror se basta qualcosa di semplice) oppure un highlighter minimale tuo. Bundle: `npm run build` deve restare ragionevole.
- **Immagine:** placeholder, non un download.
- **File grande:** l'apertura deve sembrare **istantanea** (non simulare un caricamento lento; se mostri una nota «2 MB», il contenuto visibile arriva subito, eventualmente solo l'inizio + un’indicazione della lunghezza).

### Opzionale, se entra pulito

- Aprire un file in **split** accanto alla chat (un layout a due colonne solo in quel caso, con un modo chiaro per chiudere lo split e tornare a una sola cosa).
- **«menziona @file»** nel compositore della chat: digitando `@` compare un piccolo elenco di file del progetto; sceglierne uno inserisce un chip o `@nome` nel testo. Resta finto (nessun backend).

Look invariato: puffoso, transizioni brevi, chiaro/scuro, font di sistema.

## Verifica

`cd prototype-ux && npm run build` esce 0. Aggiorna il README del prototipo (File, ⌘P, tastiera, e la scelta Note/File). Committa. Non fare push. Non accendere Vite.

Alla fine riportami: scelta su Note vs File e perché, cosa si clicca, scorciatoie, hash del commit, esito della build, limiti.

## Aggiunta layout (t72u): due barre laterali

Da includere nello stesso prototipo, insieme al browse dei file.

**Layout predefinito: due colonne laterali + riquadro principale a tutta larghezza.**

1. **Sidebar 1** (stretta, stile Slack/Discord):
   - In cima: **Attenzioni** con badge.
   - Poi i **progetti** (icona o iniziali; nome al passaggio del mouse o etichetta corta; pallino se un lavoro/agente è in corso).
   - Poi i **bot**.
   - In fondo: **Impostazioni** (tema, interruttore layout, interruttore terminale).
2. **Sidebar 2** (contestuale a ciò che è selezionato in sidebar 1), **richiudibile con ⌘B** (e Ctrl+B):
   - Se è selezionato un **progetto**, tre sezioni/schede: **File** (albero), **Agenti** (Lavori/worktree + terminali/agenti in esecuzione, con stato), **Chat** (recenti, + Nuova chat, Archiviate).
   - Se è selezionato un **bot**, la sidebar 2 è quella del bot: **Profilo**, **Attività**, **Chat**, **Progetti abilitati**.
   - Se sono selezionate le **Attenzioni**, la sidebar 2 può elencare le attenzioni e il riquadro destro mostra il dettaglio, oppure la lista sta nel riquadro: scegli la cosa più ariosa e documentala.
3. Il riquadro destro resta **una sola cosa a tutta larghezza** (file, chat, lavoro, ecc.), salvo lo split opzionale file+chat.
4. Interruttore **«Layout: una colonna / due colonne»**, predefinito **due colonne**, per confrontare con il layout precedente a una sola sidebar. Lo stato resta in memoria.

Non togliere le funzioni già presenti: solo riorganizzarle in questo schema quando il layout è «due colonne».

## Aggiunta checkbox (t73u)

I bot hanno delle **caselle** sui progetti che possono toccare, non solo interruttori vaghi.

- Nella sidebar 2 del **bot**, la sezione **Progetti abilitati** è una **checklist chiara di tutti i progetti**, una casella ciascuno (stesso significato di prima: il bot vede tutto, agisce solo su quelli spuntati; un progetto nuovo è spento).
- Lo stesso elenco è **rispecchiato dal lato progetto**: nella sidebar 2 del progetto (una riga/sezione «Bot», o nelle impostazioni del progetto) si vedono **quali bot possono agire su quel progetto**, con le **stesse caselle**, sempre allineate. Spuntare «Tester» su cortex è identico a spuntare «cortex» nella pagina di Tester. Uno stato solo, due viste.
