//! Passo zero di T10a (e T10b): che cosa regge il CLI vero di Claude Code. **Un punto solo**: le
//! costanti qui sotto sono i predefiniti; i test li cambiano da [`Compat`]. Gli esiti da verificare a
//! mano, con il comando esatto, sono nel README di `tauri/` («Passo zero di T10a»).

/// Punto 1: `--settings <file>` con un blocco `hooks` vale anche in modalità interattiva.
/// Ripiego (`false`): niente `--settings`, niente cattura (resta il segnaposto) e pausa a silenzio.
pub const HOOKS_VIA_SETTINGS: bool = true;

/// Punto 2: gli hook dell'utente restano attivi accanto a quelli di `--settings` (si sommano).
/// Se non fosse vero Cortex spegnerebbe i tuoi hook: allora `false`, e si torna al ripiego del punto 1.
pub const USER_HOOKS_KEPT: bool = true;

/// Punto 3: `claude --resume <id>` interattivo riprende una sessione nata con `-p`. La spec non ha
/// un ripiego: con `false` «Continua nel terminale» di una chat già iniziata risponde `notAvailable`
/// e la chat resta in chat (le chat mai iniziate si aprono comunque, con `--session-id`).
pub const RESUME_FROM_PRINT: bool = true;

/// Punto 4: `--resume <id>` funziona lanciato da un'altra cartella (worktree) rispetto a quella in cui
/// la sessione è nata. Ripiego (`false`, il predefinito finché non è verificato): una chat già iniziata
/// che passa a una nuova Sessione riparte «con un riassunto» (nuova sessione di Claude nella worktree);
/// la vecchia chat resta com'era.
pub const RESUME_ACROSS_WORKTREES: bool = false;

/// Punto 5 (T10b): `--settings` accetta `"theme"`. Qui non si usa ancora.
pub const THEME_VIA_SETTINGS: bool = false;

/// Punto 6 (T10b): un tema di Claude caricabile senza scrivere in `~/.claude` (es. `--plugin-dir`).
pub const THEME_PLUGIN_DIR: bool = false;

/// Gli esiti in uso (predefiniti dalle costanti; i test li cambiano).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compat {
    /// Hook iniettati con `--settings` (punti 1 e 2 insieme).
    pub hooks: bool,
    pub resume_from_print: bool,
    pub resume_across_worktrees: bool,
}

impl Default for Compat {
    fn default() -> Self {
        Compat {
            hooks: HOOKS_VIA_SETTINGS && USER_HOOKS_KEPT,
            resume_from_print: RESUME_FROM_PRINT,
            resume_across_worktrees: RESUME_ACROSS_WORKTREES,
        }
    }
}
