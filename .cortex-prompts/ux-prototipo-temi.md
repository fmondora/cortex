Sei nel repo Cortex (~/wip/personal/cortex), branch `ux-prototipo`, HEAD attuale (dopo `987785f` e il commit del prompt Agenti). Follow-up del prototipo in `prototype-ux/`. Non ricominciare da zero. Non toccare la mappa Agenti appena fatta, se non per farle rispettare il tema attivo.

Obiettivo: **temi con template** nel prototipo. Oggi ci sono solo Chiaro e Scuro (più «come il sistema»). Aggiungi **TeamSystem** e **SacredSpace**, ciascuno con il proprio look-and-feel applicato a tutta l'interfaccia (sidebar, chat, markdown, file, Agenti, bot).

Testi dell'interfaccia **in italiano**. Stesso respiro puffoso, ma i due nuovi temi devono *sembrare* i rispettivi design system, non una ricolorazione debole.

Regole:
- NON toccare `Cortex/` (codice Swift), `CortexTests/`, `Cortex.xcodeproj`, `project.yml`, `~/Applications`, `~/Library/Application Support/Cortex`. Puoi **leggere** (sola lettura) `Cortex/Theme/DesignTokens.swift`, `ThemeStore.swift` e `Cortex/Resources/Themes/theme-teamsystem.json` / `theme-system.json` per capire come l'app Swift risolve il tema globale e quello per progetto.
- **Puoi leggere e copiare** asset di design dentro `prototype-ux/`:
  - TeamSystem: solo `~/wip/teamsystem/designsystem/` (in particolare `teamsystem-tokens.css`, loghi in `assets/teamsystem-logo*.svg` / png, e se serve un pezzo della guida `teamsystem-design-system.md`). **Non toccare nient'altro sotto `~/wip/teamsystem`** (in particolare **second-me è vietato**: non aprirlo, non elencarci dentro, non copiarlo). Non scrivere in quella cartella designsystem. Non copiare lo zip né tutta `examples/` o icone non di marca.
  - SacredSpace: `~/wip/personal/designsystem/` — `tokens/sacredspace-tokens.css`, `fonts/` (css, woff2 in `fonts/web`, licenze OFL), `logo/` (svg, eventualmente png piccoli; per l'animazione di ingresso va bene il svg animato, con fallback se `prefers-reduced-motion`), `favicon/`, `README.md`, `sacredspace-design-system.html`. Non entrare in `.playwright-mcp`, `.venv`, `tools/`; non lanciare gli script di build.
- Copia i file **dentro** `prototype-ux/` (es. `public/themes/...` o `src/themes/...`) e riferiscili da lì. A runtime il prototipo non deve dipendere da percorsi in `~/wip`. Porta con i font le licenze OFL.
- Niente sudo. **Niente subagent, task, review o Playwright/MCP in background.** Tutto inline e sincrono. Non lanciare `playwright`, `npx playwright`, né server MCP.
- Nessuna chiave o token segreto. Un commit sul branch `ux-prototipo`, messaggio in italiano. Non fare push. Non committare `node_modules` né `dist`.
- `npm run build` in `prototype-ux/` deve uscire 0. **Non accendere Vite e non uccidere nulla sulla porta 5173**.

## Temi

Quattro aspetti, più «come il sistema» per Chiaro/Scuro se già c'è:

1. **Chiaro** e **Scuro**: quelli già presenti, restano.
2. **TeamSystem**: mappa i token di `teamsystem-tokens.css` (e il JSON Swift `theme-teamsystem.json`: colors, typography Roboto, spacing, radii) sulle variabili CSS del prototipo (`--bg`, `--fg`, `--accent`, `--line`, font, raggi, spazi). Logo TeamSystem nella testata della sidebar (o della barra 1, in modo discreto e allineato al design system). C'è già un `@media (prefers-color-scheme: dark)` nei token: il tema TeamSystem deve avere una variante chiara e una scura, o seguire l'impostazione chiaro/scuro dell'app in modo coerente.
3. **SacredSpace**: mappa `sacredspace-tokens.css` (inchiostro/carta/pietra, Jost per interfaccia e titoli, EB Garamond per i testi lunghi, raggio 0, stroke 2px, misura ~62ch, durata/easing). Carica i font **locali** (non Google Fonts). Logo SacredSpace in testata (simbolo piccolo in barra stretta; orizzontale se c'è spazio; versione inversa sul tema inverso). Il tema inverso del design system (`[data-theme="inverse"]`) è la variante scura. Principi da rispettare: niente colore di accento acceso (l'inchiostro è l'accento), angoli vivi, lo stato non dipende dal solo colore, contrasto testo ≥ 4,5:1.

Il **template di look-and-feel** di ogni tema (tipografia, raggi, spazi, logo, accento) si applica a **tutta** l'UI, inclusa l'anteprima markdown e la chat (larghezza di lettura, titoli, citazioni, codice).

## Dove si sceglie

- In **Impostazioni**, in globale: un **selettore di tema** con **schede di anteprima dal vivo** (non solo un menu: piccole card che sembrano già il tema, cliccabili).
- **Sovrascrivibile per progetto** e **per cartella bot**: «Come l'app» oppure un tema specifico. Il riquadro principale (e, se pulito, anche la barra 2) usa il tema della cosa aperta; la barra 1 può restare sul tema globale, o seguirlo se è più semplice — scegli una cosa e spiegalo nel README.
- Metti il selettore anche in Impostazioni bot / impostazioni del progetto, visibile senza cacciare.

## «Nuova nota da template»

Se i design system definiscono template per documenti/note, esponili come scelte **«Nuova nota da template»**, filtrate (o proposte) in base al tema attivo:

- SacredSpace: la guida parla di **carta intestata**, biglietto, busta — non di un template markdown pronto. Puoi offrire una **nota in stile carta intestata / pagina SacredSpace** (logo, misura, Jost/Garamond, angoli vivi), dichiarando nel README che è una lettura del sistema, non un file ufficiale.
- TeamSystem: non c'è un template di nota nel CSS; ci sono lastre di copertina/divisore e stile da board deck. Puoi offrire una **nota di progetto / copertina** in quello stile, stessa onestà nel README.
- Chiaro/Scuro: una nota ariosa semplice (titolo + corpo), così ogni tema ha almeno una scelta.

Il comando sta nella vista File del progetto (e della cartella bot), chiaro, tipo «Nuova nota da template». Crea una nota finta già aperta nell'editor.

## Look e stato

Tutto in memoria. Aggiorna il README (temi, dove si sceglie, override per progetto/bot, da dove arrivano gli asset, template delle note, limiti).

## Verifica

`cd prototype-ux && npm run build` esce 0. Committa. Non fare push. Non accendere Vite.

Alla fine riportami: hash del commit; dove si clicca per cambiare tema globale, per progetto e per bot, e per «Nuova nota da template»; come si distinguono i quattro temi; esito della build; limiti e spigoli. Elenca i file copiati da quali cartelle (solo design system ammessi).
