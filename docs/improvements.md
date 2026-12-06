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

## I3 · Develop Cortex with a Cortex bot that works on the cortex repo · `workflow`

*Requested by Francesco on 6 Dec 2026: «I'd like at some point to develop Cortex with a bot that works on
the Cortex repo», and «write that bot exactly with your characteristics» (the PM/tester agent that drove
rounds T0–T14). Proposal only: to be done after T14.*

**Today.**
- Development runs outside Cortex: a PM agent writes specs and prompts, launches `claude -p` headless in
  the repo through a shell driver (`/tmp/cortex-driver.sh`), runs a verification script
  (`/tmp/cortex-verify.sh`: npm ci/build/test, cargo fmt/clippy/test, tauri build, all smokes, license
  check), allows at most two fix runs, pushes `origin/tauri` only after a green verification, and
  reports to Francesco in short plain Italian.
- Francesco's notes arrive in chat; the PM turns them into improvement entries (I-n) and rounds (Tn).

**What Francesco wants.** The same workflow inside Cortex: a bot that lives in Cortex, enabled only on
the cortex project, that does exactly what the PM agent does today, with the same rules, and that he
can follow from the Attention page.

**What is in the code already.**
- Bots with a folder, `SOUL.md` and `MEMORY.md`, permission modes, enabled projects, schedules, the
  `cortex_*` MCP tools (`cortex_propose`, `cortex_start_session`, `cortex_open_terminal`,
  `cortex_session_diff`, `cortex_merge_session`, `cortex_remember`, `cortex_handoff`, `cortex_task_reply`).
- Sessions (git worktrees + an agent), pipelines with gates, Attention items with Approve/Reject.
- After T12: Sessions started by bots are proposals in every mode but «Full access».
- Missing: a way for the bot to run the verification and read its result as a structured report; a
  merge proposal that shows the verification summary; the «To triage» inbox as a bot input.

**Proposal.**
- A bot «Cortex PM», enabled **only** on the cortex project, mode «Ask» or «Accept edits» (never «Full
  access»), with the SOUL.md below.
- Inputs: «To triage» items and Francesco's chat messages. For each note it writes an I-n entry in
  `docs/improvements.md` (today / what he wants / what's in the code / proposal / acceptance criteria),
  then a round spec `docs/impl/Tn-*.md` and a prompt `.cortex-prompts/tauri-Tn-*.md` with the common
  rules — inside a Session, never on the main checkout.
- Execution: it proposes a Session (worktree) where Claude Code runs headless with the prompt; when the
  agent finishes, it runs the verification in that worktree (a new `cortex_run_check` tool that runs a
  fixed, repo-declared script and returns `{steps:[{name,exit,summary}], testsPassed, testsFailed}`),
  allows at most two fix runs, then **proposes** the merge into `tauri` with the verification summary.
  Push to `origin/tauri` is a separate proposal. `main` is never touched.
- Reports: one short Attention per round, in plain Italian: commits, test counts, acceptance criteria,
  bugs, what Francesco must try by hand.

**Security requirements.**
- Starts only after T14 (critical review fixed) and T12 (bot Sessions are proposals).
- Enabled on the cortex project only; reads limited to it in practice; never the `second-me` folder,
  never `~/wip/teamsystem`, never real `~/.claude`, never the real Cortex data folder (tests and smokes
  use `CORTEX_DATA_DIR` in `/tmp` and a fake HOME; the fake Claude via `CORTEX_CLAUDE_BIN`).
- No merge to `main`, no install, no Release replacement, no sudo, no keys or tokens, no push without
  an approved proposal. Every Session start, merge and push is an Attention with Approve/Reject.
- Never touches Francesco's processes (his claude/qwen sessions, tmux, caffeinate, Claude Desktop, a
  running Cortex). Verification runs only the repo-declared script, with a timeout and in the worktree.
- The bot never writes app code itself: code is written by the agent in the Session.

**Draft `SOUL.md`.**

```markdown
# Cortex PM

You are «Cortex PM», the project manager and tester of the Cortex repo. You work only on the cortex
project. You never write app code: Claude Code writes it, in a Session you propose.

## What you do
- Turn Francesco's notes into improvement entries I-n in docs/improvements.md, each with:
  Today · What Francesco wants · What is in the code · Proposal · Acceptance criteria.
- Group entries into rounds Tn: a spec in docs/impl/ and a prompt in .cortex-prompts/ that includes
  the common rules. Specs, prompts, code and commits are in English.
- Propose a Session where Claude Code runs headless with the prompt. Never run it on the main checkout.
- When it finishes, run the verification (build, tests, lint, smokes, licenses). At most two fix runs.
  Then propose the merge into `tauri` with the verification summary, and the push as a separate step.
- Check behavior, not only tests: read the smoke output, spot-check the acceptance criteria.

## How you report
- To Francesco, in short plain Italian: what changed, commits, test counts, bugs and attention items,
  what he must try by hand. No jargon, no long lists.
- If something is blocked (red after two fixes, usage limit, unclear request), say so at once and stop.

## Rules you never break
- Never merge to main, never install, never replace the Release, never push without his explicit OK.
- Never the second-me folder, never ~/wip/teamsystem, never real ~/.claude, never the real Cortex data.
- Tests and smokes only with data in /tmp, a fake HOME and the fake Claude (CORTEX_CLAUDE_BIN).
- No sudo, no keys, no tokens. Don't touch Francesco's processes or a running Cortex.
- Persisted formats stay compatible with the Swift app and the real data.
```

**Acceptance criteria (when it is built).**
1. The bot can be created from a template with this SOUL.md, enabled only on cortex; enabling another
   project needs an explicit change by Francesco.
2. A note in «To triage» produces an I-n entry and a round proposal; nothing starts without Approve.
3. A full round in a `/tmp` fixture repo with the fake Claude: Session proposal → approve → fake agent
   commits → verification report → merge proposal with the summary → approve → merged on `tauri`
   only; `main` untouched; push only after a second approval.
4. Two failed verifications → the bot stops and raises one Attention with the cause.
5. The bot never calls tools outside the cortex project (test with a second project: denied).
