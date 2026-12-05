# Cortex · prototipo UX

Prototipo cliccabile **a dati finti** per ragionare sul look della futura interfaccia.
Niente backend, niente agenti, niente persistenza: lo stato vive in memoria e si azzera ricaricando la pagina.
Note, file, chat e diff sono inventati (nessun file binario: le immagini sono riquadri grigi); `cortex`, `gittana` e `finance` sono solo etichette.

Stack: Vite, React 19, TypeScript, Tailwind CSS 4, lucide-react (lo stesso previsto per la UI Tauri).

## Avvio

```sh
cd prototype-ux
npm install
npm run dev
```

Poi apri <http://localhost:5173> (se la porta è occupata Vite propone la successiva e la stampa nel terminale).

`npm run build` controlla i tipi e produce `dist/`. `npm run preview` serve la build.

## Layout: una colonna o due colonne

Impostazioni → **Layout**. Predefinito **due colonne**; «una colonna» è la sidebar unica di prima, per
confrontare. Lo stato resta solo in memoria. In entrambi il riquadro principale è una cosa sola a tutta
larghezza (salvo lo split file + chat).

**Due colonne**

- **Barra 1, stretta** (stile Slack/Discord): in cima **Attenzioni** con il badge; poi i **progetti** (iniziali
  e nome corto sotto, nome intero al passaggio del mouse; pallino verde che pulsa se un agente è al lavoro,
  pallino d'accento se c'è un'attenzione); **+** crea un progetto nuovo; poi i **bot**. In fondo il pulsante della
  seconda barra e **Impostazioni** (Layout, Terminale, Tema), in un pannellino che si chiude con Esc.
  Clic su un progetto: riprende la sua ultima chat; se ci sei già, riapre la seconda barra.
- **Barra 2, contestuale**, si apre e chiude con **⌘B** (o **Ctrl+B**, anche mentre scrivi) o con il pulsante
  in fondo alla barra 1:
  - **progetto**: tre schede **File** (l'albero compatto: stesso filtro, stessa tastiera e stesse cartelle aperte
    della vista File, «Note» in cima; sotto, il collegamento alla vista File a tutta larghezza), **Agenti** (agenti
    in esecuzione con il passo corrente, il terminale `zsh`, i Lavori con il loro stato), **Chat** (+ Nuova chat,
    recenti, Archiviate). La scheda segue ciò che apri: un file porta su File, un Lavoro su Agenti.
    In fondo, sempre visibile, la sezione **Bot** con le caselle (vedi sotto);
  - **bot**: **Profilo**, **Attività**, **Chat** (pallino se ti aspetta) e la checklist **Progetti abilitati**;
  - **Attenzioni**: niente seconda barra. La lista resta nel riquadro principale, a tutta larghezza: le card con
    Approva e Scarta hanno bisogno di spazio, e un elenco più un dettaglio vuoto sarebbe stato più stretto e più lento.

**Una colonna**: la sidebar di prima (progetti espandibili con Chat, File, Lavori; bot; Impostazioni in fondo,
ora con anche l'interruttore Layout). Il Profilo del bot contiene anche l'Attività, come prima.

## Bot e progetti: le caselle

Un bot **vede tutti** i progetti e **agisce solo** su quelli spuntati. Un progetto nuovo (il **+** nella barra 1)
parte senza spunte per tutti i bot.

C'è **uno stato solo** (`bot.enabled` nello store) e tre viste della stessa casella, che si aggiornano insieme:

- barra 2 del **bot** → **Progetti abilitati**: una casella per ogni progetto;
- barra 2 del **progetto** → sezione **Bot** in fondo: una casella per ogni bot («1 di 2 possono agire»);
- **Profilo** del bot nel riquadro principale (in entrambi i layout).

Spuntare Tester nella barra di cortex è la stessa cosa che spuntare cortex nella barra di Tester.
«Fai un giro adesso» (scheda Attività) e la sveglia leggono le caselle nel momento in cui girano.

## Cosa provare

- **Impostazioni**: dove sta il terminale (nella chat o nella barra) e il tema (Auto, Chiaro, Scuro).
- **Chat**: Invio invia, ⇧Invio va a capo. La risposta arriva a pezzi, simulata.
  Sali a leggere durante lo streaming: non ti riporta giù, compare «Vai in fondo».
  La prima risposta della chat «Bozze del manifesto lorem» ha la riga «3 strumenti usati».
  Il piè di pagina «cartella: … · sola lettura» apre un piccolo menu.
- **Progetti**: clic sul nome (o sulla freccia, se il progetto è chiuso) riprende l'ultima chat del progetto.
- **Chat recenti e archiviate**: per progetto si vedono al massimo 5 chat recenti; quelle ferme da più di
  4 giorni finiscono in «Archiviate», richiudibile. Cortex ne ha 7, di cui 3 archiviate; finance 1.
  Scrivere in una chat archiviata la riporta tra le recenti.
- **Nuova chat**: «+ Nuova chat» in cima alle chat di ogni progetto, un clic. Il titolo «Nuova chat» si
  sostituisce da solo con le prime parole del primo messaggio. «Domande sul glossario» è già vuota.
- **Lavoro**: diff con Approva e Scarta (e Annulla). Approvare il lavoro di gittana toglie un'attenzione.
- **Bot**: schede Profilo, Attività (solo con due colonne) e Chat. Creazione e manutenzione sono nella sezione
  qui sotto, «Bot: creare e mantenere». Il Tester agisce su cortex e gittana, non su finance.
  Rispondere al Revisore nella scheda Chat toglie la sua attenzione.
- **Sveglia del Tester**: 4 secondi dopo l'avvio (una volta per caricamento) il Tester si sveglia: una riga
  nel suo feed, il badge sale di due, in Attenzioni arrivano una proposta su cortex (Approva avvia il
  Lavoro e ci porta lì, Scarta la chiude) e una segnalazione su finance, dove non ha il permesso
  (Ricevuto o Scarta, nessun Lavoro aperto). Le caselle si rileggono al risveglio: togli cortex o spunta
  finance nei primi 4 secondi e la proposta diventa segnalazione, o viceversa. Ricarica per rivederla.
  Se spegni cortex prima di approvare, Approva si disattiva: la proposta si può solo scartare.
  I Lavori aperti dai bot girano 6 secondi, poi diventano «da rivedere» con un diff finto.
- **Terminale**: finto, accetta `echo …`, `pwd`, `clear`.

## Bot: creare e mantenere

### Creare

**+ Nuovo bot**: in fondo ai bot della barra 1 (con una colonna, «+ Nuovo bot» sotto l'elenco dei bot). Si apre un
foglio da destra, a passi, che si chiude con Esc o con la ×.

- **Da dove parti**: un modello (**Tester**, **Revisore**, **Documentarista**, **Vuoto**) oppure **«Descrivilo a
  parole»**: scrivi due righe, «Genera una bozza di SOUL.md» (o ⌘Invio) e dopo un attimo compare una bozza
  finta che riprende la descrizione. Nessun modello viene chiamato.
- **1 · Nome e aspetto**: nome (obbligatorio), una riga su cosa fa, icona e colore, con l'anteprima.
- **2 · Piattaforma**: Claude, Codex, Qwen, Grok, con la tabella delle capacità. «Sì» e «no» vengono dal README
  di Cortex (provati a mano a fine novembre 2026); il resto è **«da verificare»**. Nel prototipo è solo un'etichetta.
- **3 · Permesso e memoria**: le quattro modalità di Orca, una riga di aiuto per ciascuna: **Chiedi**,
  **Accetta modifiche**, **Approva per me**, **Accesso completo** (in rosso). Sotto, la memoria (vedi più giù).
- **4 · Progetti abilitati**: tutti i progetti, **nessuno spuntato**. Alla creazione diventano le stesse caselle
  della barra del progetto.
- **5 · Trigger**: «Messaggi in chat» (interruttore) e gli **orari** («ogni giorno alle 9:00», «nei giorni
  feriali alle 18:00»…), da aggiungere e togliere.
- **6 · SOUL.md**: l'anteprima modificabile (Anteprima / Modifica), il riepilogo e **Crea bot**.

I pallini in alto portano a un passo già visto. Il bot nuovo compare subito nella barra e si apre il suo Profilo.

### Mantenere (Profilo)

In cima le azioni, poi tutto modificabile:

- **Metti in pausa / Riprendi**: in pausa l'icona si sbiadisce e ha un piccolo ⏸ nella barra (con una colonna
  «in pausa» accanto al nome); un nastro in cima al Profilo dice cosa non fa. Niente sveglia (il Tester in pausa
  nei primi 4 secondi lo scrive nel registro e non propone niente) e «Fai un giro adesso» è disattivato.
  La chat risponde lo stesso.
- **Duplica**: «… (copia)», stessa anima, stessi permessi, caselle e trigger; la memoria e il registro ripartono
  vuoti. Si apre subito.
- **Archivia**: sparisce dalla barra e dalle caselle della barra del progetto, non gira. Lo ritrovi nel
  pulsantino **🗄 N** sotto «Nuovo bot» (un pannellino con «Ripristina»), o con una colonna in **«Bot archiviati»**,
  richiudibile. Il suo Profilo resta apribile, con «Ripristina» in cima.
- **Elimina**: dialogo di conferma rosso, che dice cosa sparisce (anima, memoria, chat, registro, Attenzioni
  aperte) e cosa resta (i Lavori). Poi si torna alle Attenzioni.
- **SOUL.md**: editor markdown 720px, Anteprima / Modifica.
- **Memoria**: l'interruttore e MEMORY.md con le voci (il Tester ne ha tre, il Revisore una).
- **Trigger**, **Permesso**, **Progetti abilitati** (le stesse caselle di sempre), **Piattaforma**, **Nome e aspetto**.

**Attività** è il **registro dei giri**: per ogni giro l'ora, il trigger («sveglia · 8:00», «a mano», «dopo un
Lavoro pronto»), il progetto, l'esito, la durata e, se c'è, «Apri il Lavoro» o «Vedi in Attenzioni» (che
diventa «attenzione chiusa» quando l'hai risolta). Le righe senza pallino pieno sono eventi (pausa, approvazioni).
Ci sono già tre giri del Tester e uno del Revisore; si aggiungono quelli di «Fai un giro adesso» e della sveglia.
Con «Accesso completo» un giro applica il Lavoro da solo (finisce «approvato», senza revisione).

### Correggere l'anima dalla chat

Nella **Chat** di un bot scrivi qualcosa con **«d'ora in poi …»** (anche «da adesso in poi», «d'ora in avanti»,
«in futuro», all'inizio o in fondo alla frase), es. «d'ora in poi rispondi con tre righe al massimo».
Il bot risponde con una **scheda «Proposta per SOUL.md»**: un diff piccolo nella sezione «Regole dalla chat»
(la prima volta toglie la riga segnaposto e aggiunge la regola, poi aggiunge e basta). **Applica** aggiorna il
SOUL.md del Profilo («Vedi nel Profilo»); **Scarta** la chiude senza toccare niente. Se fermi la risposta a metà,
la scheda non arriva.

### Memoria: scrive da sola o propone? (da provare)

Domanda aperta, quindi è un interruttore per bot, visibile nel Profilo e al passo 3 della creazione:

- **«Memoria: propone e approvo io»** (predefinito): una voce nuova entra **in attesa**, evidenziata, con Approva
  e Scarta; nasce anche un'**Attenzione** («Tester vuole ricordare una cosa») con gli stessi due pulsanti.
- **«Memoria: scrive da sola»**: la voce entra subito, «scritta da sola», con **Annulla**.

Per provarlo: **«Simula un ricordo»** nell'intestazione di MEMORY.md (Profilo) o accanto a «Fai un giro adesso»
(Attività; lì compare anche un riquadro con la voce appena nata). Le voci approvate si tolgono con la × al passaggio.

## File (e dove sono finite le Note)

**Scelta: le Note stanno dentro File.** Una nota è un file `.md` del progetto: ha un percorso
(`notes/glossario-lorem.md`, `docs/architettura.md`, `README.md`…) e si apre nello stesso editor arioso di
prima (Lettura / Modifica, 720px). Un solo posto per i contenuti del progetto invece di due elenchi che si
sovrappongono. Perché restino facili da trovare:

- in cima all'albero c'è la cartella intelligente **«Note»**, aperta di default: raccoglie *tutti* i `.md` del
  progetto, ovunque siano, con il titolo della nota e il percorso accanto;
- la voce **File** nella sidebar (una colonna) dice quante note ha il progetto («File · 5 note»); con due
  colonne la cartella «Note» è anche in cima all'albero della scheda File;
- **⌘P** trova una nota anche per titolo, non solo per nome del file.

**Vista File** (voce «File» di ogni progetto):

- albero stile editor: cartelle annidate, `.md`, `.swift`, `.ts`, `.json`, due immagini finte e un file
  grande (`data/registro-semi.json`, «grande · 2,1 MB»). Cortex ha l'albero più ricco; gittana e finance pochi file;
- le cartelle si aprono e chiudono con un'animazione breve; lo stato dell'albero resta quando apri un file e torni;
- **filtro** per nome in cima: restringe l'albero mentre scrivi (cerca anche nei percorsi e nei titoli delle
  note), apre tutte le cartelle che contengono qualcosa e sottolinea dove combacia. Esc lo cancella;
- **Recenti**: i file aperti di recente, come pastiglie sotto il filtro;
- **breadcrumb** in alto a sinistra: ogni cartella è cliccabile e riporta all'albero con il fuoco su di lei.

**Aprire un file** lo mostra a tutta larghezza:

- `.md`: l'editor delle note;
- codice e JSON: sola lettura, numeri di riga, evidenziazione fatta in casa (`src/highlight.ts`, poche
  decine di righe, nessuna libreria);
- immagini: un riquadro grigio con nome e dimensioni, niente download;
- file grande: compare subito, con le prime 300 righe e la lunghezza totale. Nessun caricamento simulato.

**Split accanto alla chat**: «Accanto alla chat» nell'intestazione di un file lo apre a destra dell'ultima
chat del progetto. Nello split: ⤢ lo riapre a tutta larghezza, «Chiudi» torna alla sola chat. La chat resta
montata: aprire o chiudere lo split non interrompe una risposta in arrivo.

**@file nella chat**: nel compositore di una chat di progetto, `@` apre un piccolo elenco dei file (prima i
recenti), filtrato da quello che scrivi. ↑↓ sceglie, Invio o Tab inserisce `@percorso`, Esc chiude. Nel
messaggio inviato `@percorso` diventa un chip: un clic apre il file nello split. Tutto finto, nessun backend.

### Scorciatoie

| Dove | Tasto | Cosa fa |
| --- | --- | --- |
| ovunque | **⌘P** / **Ctrl+P** | apri veloce: ricerca fuzzy sui file del progetto corrente (o dell'ultimo visitato) |
| due colonne | **⌘B** / **Ctrl+B** | apre e chiude la seconda barra |
| apri veloce | ↑ ↓ · Invio · ⌘Invio · Esc | sceglie · apre · apre accanto alla chat · chiude |
| filtro | ↓ · Invio · Esc | entra nell'albero · apre il primo file · cancella |
| albero | ↑ ↓ · Home / Fine | si muove (↑ sulla prima riga torna al filtro) |
| albero | → / ← | apre / chiude la cartella (→ su una cartella aperta entra, ← su un file sale alla cartella) |
| albero | Invio / Spazio | apre il file, o apre/chiude la cartella |

L'albero della scheda File (barra 2) ha la stessa tastiera; le cartelle aperte sono le stesse della vista File.

## Limiti

- Tutto finto e in memoria: layout, caselle, progetti nuovi, bot nuovi, anime, memorie e cartelle aperte si
  azzerano ricaricando.
- Bot: la piattaforma e la modalità «Approva per me» non cambiano niente nella simulazione (Approva per me si
  comporta come Accetta modifiche, con una riga in più nel registro). Il significato preciso delle quattro modalità
  di Orca è una mia lettura, da verificare. Gli orari dei trigger non fanno partire niente: l'unica sveglia è
  quella della demo, 4 secondi dopo l'avvio. Clic fuori dal foglio «Nuovo bot» lo chiude e perde la bozza.
  I bot nuovi rispondono in chat con due frasi di repertorio.
- Un progetto nuovo non ha file né lavori; si può solo chattarci e spuntarlo per i bot.
- La barra 1 non si riordina e i progetti non si rinominano. Il terminale è uno solo per progetto.
- Con la seconda barra chiusa, le schede del bot restano raggiungibili dall'intestazione del bot; quelle del
  progetto no (File con ⌘P o dalla vista File, Chat e Lavori dalle Attenzioni o riaprendo con ⌘B).

