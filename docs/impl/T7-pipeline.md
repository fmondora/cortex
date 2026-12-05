# T7: pipeline di cooperazione agentica

*Spec di implementazione, rev. 1, 5/12/2026. Regole comuni: `00-regole-comuni.md`. Riferimento: piano §5.5, prototipo commit `2e479a4`. Le pipeline **non sono CI**.*

## Obiettivo

Definire, vedere ed eseguire pipeline come **grafo di passi di agenti** con consegne, sfide, cancelli HITL/HOTL/COMMAND, specifica viva, `questions.md` e registro del notaio; lavagna + linea del tempo; **«Leggi con l'AI»** che propone una pipeline dall'inventario della cartella.

## Fuori scope

Editor grafico libero (trascinamento) in v1: la lavagna dispone i nodi in automatico. Esecuzione distribuita su più macchine.

## Dati

Nel progetto: `.cortex/pipelines/<id>/pipeline.json` (nodi, archi `handoff | challenge`, cancelli `{ owner, schema: HITL | HOTL | COMMAND, control: IN | ON, command?, timeout? }`), `spec.md`, `questions.md` (domande bloccanti con default), `runs/<runId>/notary.jsonl` (voci con `prevHash`, `hash`, passo, esito, richieste accettate/respinte). *Default, modificabile*: dentro il repo del progetto, così la pipeline si versiona con il codice.

## Rust

`pipeline/model.rs` (validazione: niente cicli di consegna, cancelli con proprietario), `pipeline/run.rs` (un passo parte quando le consegne sono fatte e nessuna domanda lo blocca; i passi girano come turni di agente o di bot via T1/T5 con CLI finto nei test; HITL aspetta Francesco → Attenzione `pipelineGate`; HOTL passa dopo il timeout se nessuno interviene; COMMAND esegue il comando nel worktree e passa se esce 0), `pipeline/notary.rs` (catena di hash SHA-256, verifica di integrità), `pipeline/infer.rs` («Leggi con l'AI»: inventario dalla mappa di T6 + un turno di agente che propone il grafo in JSON; **non cambia gli id esistenti**; il risultato è una proposta). Comandi: `list_pipelines`, `load_pipeline`, `save_pipeline`, `start_run(onEvent: Channel)`, `gate_decision(runId, gateId, approve|reject, note)`, `answer_question`, `verify_notary(runId)`, `infer_pipeline(projectId, onProgress: Channel) -> Proposal`.

## Frontend

Lavagna (consegne linee piene, sfide tratteggiate, cancelli con schema e «aspetta te»), notaio a lato («Dove siamo, adesso» + voci), linea del tempo del giro (fatto / in corso / in attesa del gate / bloccato, e chi esegue), spec e `questions.md` (Tieni il default / Rispondi), «Leggi con l'AI» con inventario, proposta, Accetta / Modifica / Scarta, «Debolezze trovate». Cancelli anche in Attenzioni e In esecuzione ora.

## Criteri di accettazione

1. Validazione del grafo; ordine di esecuzione con consegne parallele; domanda bloccante che ferma un passo e lo sblocca con default o risposta.
2. Cancelli: HITL aspetta e crea Attenzione; HOTL passa al timeout (orologio finto); COMMAND esito 0/≠0.
3. Notaio: catena verificabile; una voce alterata è segnalata.
4. Esempio «Fonderia» (fixture) eseguito con agenti finti fino al primo cancello HITL.
5. `infer_pipeline` con agente finto: proposta valida, id esistenti invariati, debolezze elencate.

## Rischi

Costi e durata dei giri reali: budget per pipeline. Proposte dell'AI non valide: validazione obbligatoria prima di Accetta.
