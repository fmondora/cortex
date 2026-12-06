# T10b: il terminale prende il tema, e trovi i tuoi messaggi

*Spec di implementazione, rev. 1, 6/12/2026. Regole comuni: `00-regole-comuni.md`. Dipende da T10a: il file `--settings` dei terminali Claude, gli hook e il passo zero. Richiesta di Francesco: «far prendere al terminale le caratteristiche del tema, non il font ma i colori», «portare i colori della shell vicini a quelli del tema: oggi faccio confusione a capire e trovare i messaggi che ho scritto io».*

## Obiettivo

1. **Il terminale prende i colori del tema** (non il carattere): palette ANSI, contrasto, contorno, e la TUI di Claude in modalità ANSI.
2. **Nel terminale trovi subito quello che hai scritto tu**, nella shell e in Claude, e puoi scegliere se i colori seguono il tema.

## Fuori scope

Carattere del terminale (resta in Impostazioni › Terminale). Editor colore per colore. Scrivere in `~/.claude` (temi, impostazioni) o nei file della shell dell'utente.

## 1. Il terminale prende il tema

### Stato di partenza

`xtermTheme` (`tauri/src/terminal/registry.ts`) prende dal tema solo sfondo (`--term-bg`), testo (`--fg`), cursore e selezione (`--accent`). La palette ANSI è quella standard di xterm, che sui temi chiari si legge male. Il carattere resta com'è: lo decide Impostazioni › Terminale.

### Da fare

- **Palette ANSI a 16 colori dal tema**, ricalcolata a ogni cambio di tema o variante come oggi. Corrispondenza di partenza (*default, modificabile*):
  - nero = `ink`, bianco = `surface`;
  - rosso = `danger`, verde = `success`, giallo = `warning`, blu = `info`, magenta = `accent`, ciano = `wikilinkForeground` (o `info` schiarito);
  - versioni «bright»: lo stesso colore, più chiaro sui temi scuri e più scuro sui temi chiari;
  - grigi = `ink2`/`ink3`.
  - Un tema importato può dichiarare una sua chiave `terminal` con i 16 colori, che vince sulla corrispondenza.
- **Contrasto minimo**: `minimumContrastRatio` di xterm a 4,5. Corregge anche i colori RGB scritti direttamente dai programmi.
- **Contorno**: padding interno dagli spazi del tema, raggio dai `radii`, colori della scrollbar e della testata dal tema, colore dei link (OSC 8 e URL riconosciuti) da `accent`.
- **La TUI di Claude.** Dalla documentazione (code.claude.com/docs/en/settings-reference, voce `theme`, e /terminal-config):
  - i temi `dark` e `light` di Claude Code usano colori propri, che la palette ANSI non tocca;
  - i temi `dark-ansi` e `light-ansi` usano «only your terminal's ANSI color palette»;
  - `--settings` applica chiavi per una sola esecuzione, senza toccare `~/.claude/settings.json`.
  - Quindi i terminali Claude aperti da Cortex aggiungono `"theme": "light-ansi"` o `"dark-ansi"`, secondo la variante effettiva di Cortex, allo stesso file `--settings` degli hook (T10a). Così Claude prende i colori del tema.
  - Interruttore in Impostazioni › Terminale: «Claude usa i colori del tema», acceso per default. Spento, Claude usa il tema dell'utente.
  - Se cambi variante mentre un terminale è vivo, il tema di Claude non cambia fino a Riapri. La palette ANSI invece cambia subito, quindi il cambio si vede comunque.
  - L'uso di `theme` dentro `--settings` non è un esempio documentato: è il punto 5 del passo zero di T10a.

## 2. Trovare i tuoi messaggi nel terminale

Francesco: «faccio confusione a capire e trovare i messaggi che ho scritto io». Oggi nella TUI di Claude il tuo messaggio (`❯ …`) e la risposta hanno lo stesso colore. Nella shell, i comandi si perdono nell'output.

### Colori regolabili

- Impostazioni › Terminale › **Colori**:
  - «Dal tema» (predefinito): parte 1;
  - «Classici»: la palette di xterm di oggi.
- Accanto, un'anteprima dei 16 colori sullo sfondo del tema e una riga d'esempio con prompt, output, errore e messaggio tuo.
- Un tema importato può ridefinire i colori con la chiave `terminal` (parte 1). Non c'è un editor colore per colore in T10b.

### Segni sulle righe tue

- **Shell (zsh, bash, fish).** Integrazione con le sequenze OSC 133 (inizio prompt, inizio comando, fine comando con codice d'uscita), come fanno altri terminali.
  - Cortex la inietta all'avvio senza toccare i file dell'utente. Per zsh un `ZDOTDIR` in `<data>/shell-integration/` carica **prima** i file dell'utente (`.zshenv`, `.zprofile`, `.zshrc`, `.zlogin` dalla `ZDOTDIR` originale o da `$HOME`) e poi aggiunge i propri `precmd`/`preexec`. Per bash `--rcfile` con lo stesso schema, per fish `--init-command`.
  - Ogni riga di comando ha una barretta a sinistra nel colore `accent`, con le decorazioni di xterm. Un comando uscito con errore ha la barretta `danger`.
  - Interruttore in Impostazioni › Terminale, acceso per default. Se l'integrazione non si carica (shell esotica, configurazione che la sovrascrive), il terminale funziona come oggi, senza segni.
- **Claude.** Due strade. La prima che il passo zero di T10a conferma diventa quella usata, e la seconda resta come ripiego.
  1. **Tema di Claude con lo sfondo del messaggio utente.** I temi personalizzati di Claude Code si basano su un tema di partenza (`"base": "light-ansi"`) e ridefiniscono singoli colori (code.claude.com/docs/en/terminal-config, «Create a custom theme»). Se fra i colori ridefinibili c'è quello del messaggio utente, Cortex porta un **suo** tema, con il messaggio utente su una fascia tenue di `accent`. Il tema va caricato senza scrivere in `~/.claude/themes`: per esempio come plugin di Cortex con `--plugin-dir` e `"theme": "custom:cortex:<slug>"` in `--settings`. Che un plugin caricato così possa portare un tema, e quali colori si ridefiniscono, è il punto 6 del passo zero di T10a.
  2. **Ripiego: decorazioni di xterm** sulle righe che Claude stampa come messaggio utente (prefisso `❯ ` a inizio riga, fuori dal riquadro di input in fondo), con la stessa barretta `accent` della shell. È un'euristica legata all'aspetto della TUI: si spegne da sola se in un terminale non trova nessuna riga dopo un `UserPromptSubmit` (hook di T10a), e lo dice nel README.
- **Navigazione:** ⌘↑ / ⌘↓ salta al tuo comando o messaggio precedente o successivo (marcatori di xterm, scroll con la riga in alto). Funziona in tutti e due i casi. Nella barra di ricerca del terminale, un filtro «solo i miei».

## CLI finto

Quello di T10a, più:
- una modalità che stampa righe `❯ <testo>` come messaggio utente dopo ogni riga ricevuta;
- con `FAKE_CLAUDE_NO_ECHO=1` non le stampa (per il ripiego che si spegne).

## Criteri di accettazione

1. **Palette.** Per ogni tema incluso, chiaro e scuro, i 16 colori ANSI hanno contrasto ≥ 4,5 sullo sfondo, tranne nero e bianco del colore dello sfondo (test vitest su `xtermTheme`). Una chiave `terminal` in un tema importato vince sulla corrispondenza. `minimumContrastRatio` = 4,5. «Classici» ripristina la palette di xterm.
2. **Tema di Claude.** L'argv di un terminale Claude contiene `--settings` con `"theme"` uguale a `light-ansi` o `dark-ansi` secondo la variante effettiva, e niente `theme` se l'interruttore è spento. Shell e altri agenti non ricevono `--settings`. Se il passo zero ha confermato il punto 6, `"theme": "custom:cortex:<slug>"` e il plugin del tema dal bundle, senza file scritti sotto il `HOME` finto.
3. **Shell.** `/bin/zsh` con un `HOME` finto che ha un `.zshrc` suo (che imposta una variabile): la variabile c'è (i file dell'utente sono stati caricati), e dopo `echo a` e `false` ci sono due marcatori, il secondo con errore. Nessun file in `HOME` viene creato o modificato. Una `ZDOTDIR` dell'utente già impostata viene rispettata. Interruttore spento: nessuna integrazione, nessun marcatore.
4. **Claude, ripiego.** Col finto, le righe `❯ ` hanno la decorazione. Con `FAKE_CLAUDE_NO_ECHO=1` il ripiego si spegne dopo il primo `UserPromptSubmit` senza righe.
5. **Navigazione.** ⌘↑/⌘↓ portano ai marcatori nell'ordine giusto; il filtro «solo i miei» trova solo righe con marcatore.
6. **vitest.** Anteprima dei colori in Impostazioni; interruttori; etichette dal glossario (il test di T9 resta verde).
7. **Smoke `CORTEX_SMOKE=terminal-theme`** (dati e `HOME` in `/tmp`): apre `/bin/zsh`, scrive `echo a` e `false`, stampa `{"smoke":"ok","ansi16":true,"marks":2,"errorMarks":1,"homeUntouched":true}` ed esce con 0.
8. Gli smoke T0–T10a restano verdi. Verifica standard di `00-regole-comuni.md`.

## Rischi

- **Tema via `--settings`** dedotto dalla documentazione: passo zero, e ripiego sulla sola palette.
- **Integrazione della shell**: l'ordine di caricamento di zsh è delicato. Prima i file dell'utente, poi Cortex. Mai sovrascrivere i `precmd` dell'utente: si aggiungono. Una configurazione che rompe l'integrazione deve lasciare un terminale funzionante, senza segni.
- **Euristica `❯ `** per Claude: dipende dalla TUI. Si spegne da sola, e il tema di Claude (strada 1) è la soluzione vera.
- **Contrasto minimo** che altera colori scelti apposta da un programma: è il prezzo della leggibilità; con «Classici» si torna a xterm puro.

## Release e processi

Come T10a. Se il bundle Release è in uso, costruisci in `src-tauri/target/release-t10b/`.
