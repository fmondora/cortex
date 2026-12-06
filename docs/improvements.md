# Improvements

Migliorie raccolte man mano, da fare insieme in un round dedicato. Ogni voce ha un tag: `usability`, …

## I1 · «In corso» dice chi ha avviato cosa, e da dove · `usability`

*Segnalata da Francesco il 6/12/2026, screenshot della pagina In corso con due terminali Claude.*

**Cosa si vede oggi.**
- Ogni voce dice «Claude Code · Claude Code», poi «Terminale · \<progetto\> · avviato da te · da N min».
- Il nome del programma e il titolo del terminale sono uguali e si ripetono: è il caso padre = figlio che T9 vieta.
- L'icona «In corso» nella barra 1 mostra solo il numero (2).

**Cosa vuole Francesco.** Capire da chi è stata avviata ogni cosa: da te in un repo, da un agente, da un bot, da una pipeline, da un orario. Se l'ha avviata qualcuno, vedere **chi** (nome del bot, dell'agente, della chat, della pipeline).

**Cosa c'è già nel codice** (`tauri/src-tauri/src/running.rs`):
- `RunningItem` porta già `started_by: Starter`, con `User | Chat{id} | Terminal{id} | Schedule | Bot{id} | Agent{id} | Pipeline{id}`, più `project_id` e `kind`.
- Mancano due cose: il **nome** dietro l'id e la **cartella di lavoro** (progetto o Sessione/worktree).

**Proposta.**
- **Riga 1:** il titolo della cosa, senza ripetere il programma quando coincide. «Claude Code», non «Claude Code · Claude Code». Un terminale rinominato: «Revisione T10 · Claude Code».
- **Riga 2:** chi l'ha avviata, per nome e cliccabile verso la fonte: «da te», «dal bot Revisore», «dalla chat "Spec T10"», «dalla pipeline Rilascio, passo 3», «dall'orario delle 9:00», «dall'agente \<nome\>».
- **Riga 3:** dove gira: progetto · cartella (progetto o Sessione `cortex/<slug>`) · da quanto.
- **Raggruppamento** facoltativo per avviatore (Tu · Bot · Pipeline · Orari), con i conteggi. Lo stesso nella striscia «In esecuzione ora».
- **Barra 1:** il tooltip del badge riassume: «2 in corso: 2 terminali avviati da te».
- Le etichette nuove passano dal glossario di T9.

**Da verificare quando si fa:** che ogni punto che avvia qualcosa (turni di chat, terminali, Sessioni, bot, pipeline, orari) passi il `Starter` giusto e non sempre `User`.

## I2 · Cortex in inglese · `i18n`

*Richiesta di Francesco il 6/12/2026: «perché è tutto in ITA? lo vorrei in ENG».*

**Oggi.**
- `docs/impl/00-regole-comuni.md` impone «Testi in italiano» e messaggi d'errore (`CortexError`) in italiano.
- Il glossario di T9 (`tauri/src/ui/labels.ts`) centralizza solo le etichette di navigazione.
- Il resto è scritto in chiaro: testi italiani in circa 58 file del frontend e circa 250 stringhe accentate nel Rust, più quelle senza accenti. Sono stime da `grep`.

**Proposta.**
- Un catalogo unico di stringhe con chiavi, esteso a partire da `labels.ts`. Nessun framework i18n pesante, salvo motivarlo.
- Lingua predefinita **inglese**. L'italiano di oggi diventa il secondo catalogo quasi gratis.
- Scelta in Impostazioni › Generali, con predefinito la lingua di sistema o l'inglese.
- I messaggi del Rust (`CortexError`, avvisi, testi delle Attenzioni) passano per chiavi e argomenti, non per frasi già composte, così la UI li rende nella lingua scelta.
- Test che fallisce se nella UI compare una stringa non presa dal catalogo, estendendo quello di T9, e se le due lingue non hanno le stesse chiavi.
- Va cambiata la regola «Testi in italiano» in `00-regole-comuni.md`. Specifiche, commenti e messaggi di commit restano in italiano.

**Quando.** Dopo T10a, T10b e T11, che stanno aggiungendo testi italiani adesso. Un round dedicato che estrae tutto in una volta costa meno che inseguire i testi round per round.
