Sei nel repo Cortex (~/wip/personal/cortex). Round 7b, follow-up del prompt 07 (leggilo: .cortex-prompts/07-etichette-agenti.md). Stesse regole: niente second-me, solo /tmp per i test, niente sudo, nessun subagent/task/review in background (modalità -p), solo nativo, un commit con test, build+test con il comando DEVELOPER_DIR xcodebuild, non fare push. Nei test non lanciare mai il vero grok.

Aggiungi al registro provider degli agenti «Grok Build» (xAI), se non c'è già:
- eseguibile `grok` (sul Mac: grok 1.0.92 in ~/.grok/bin; il rilevamento via login shell deve trovarlo, altrimenti cerca anche ~/.grok/bin come percorso noto).
- default: `grok -p <prompt> --permission-mode acceptEdits --cwd <worktree> --output-format plain --no-alt-screen` (array di argomenti, prompt come singolo argomento).
- vietati di default `--always-approve` e `--permission-mode bypassPermissions` (aggiungili al test sui flag pericolosi e all'avviso rosso in Impostazioni).
- abilitato solo se rilevato, con versione mostrata.
Test: argomenti esatti, flag vietati, rilevamento con PATH finto. Aggiorna README. Riporta hash del commit e numero di test.
