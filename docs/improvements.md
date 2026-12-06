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
