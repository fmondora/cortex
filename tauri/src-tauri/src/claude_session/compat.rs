//! Passo zero di T10a (e T10b): che cosa regge il CLI vero di Claude Code. **Un punto solo**: le
//! costanti qui sotto sono i predefiniti; i test li cambiano da [`Compat`]. Gli esiti da verificare a
//! mano, con il comando esatto, sono nel README di `tauri/` («Passo zero (da verificare a mano)»).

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

/// Punto 5 (T10b): `--settings` accetta `"theme": "light-ansi" | "dark-ansi"` per una sola
/// esecuzione (senza memorizzarlo nella configurazione dell'utente). Acceso secondo la
/// documentazione (voce `theme` di settings-reference); da verificare a mano. Ripiego (`false`):
/// niente `theme`, Claude usa il suo tema e Cortex cambia solo la palette ANSI del terminale.
/// Spento dall'utente con Impostazioni › Terminale › «Claude usa i colori del tema».
pub const THEME_VIA_SETTINGS: bool = true;

/// Punto 6 (T10b): un tema personalizzato di Claude caricabile senza scrivere in `~/.claude`
/// (plugin di Cortex con `--plugin-dir` e `"theme": "custom:cortex:<slug>"`), che ridefinisce lo
/// sfondo del messaggio utente. **Spento**: il formato non è verificato. Ripiego in uso: le
/// decorazioni di xterm sulle righe `❯ ` (vedi `src/terminal/marks.ts`). Acceso, il formato del
/// plugin è in `claude_session/theme.rs` (da confermare prima, vedi README).
pub const THEME_PLUGIN_DIR: bool = false;

/// Gli esiti in uso (predefiniti dalle costanti; i test li cambiano).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compat {
    /// Hook iniettati con `--settings` (punti 1 e 2 insieme).
    pub hooks: bool,
    pub resume_from_print: bool,
    pub resume_across_worktrees: bool,
    /// Punto 5: `theme` nel file `--settings`.
    pub theme_via_settings: bool,
    /// Punto 6: il tema di Claude portato da un plugin di Cortex (`--plugin-dir`).
    pub theme_plugin: bool,
}

impl Default for Compat {
    fn default() -> Self {
        Compat {
            hooks: HOOKS_VIA_SETTINGS && USER_HOOKS_KEPT,
            resume_from_print: RESUME_FROM_PRINT,
            resume_across_worktrees: RESUME_ACROSS_WORKTREES,
            theme_via_settings: THEME_VIA_SETTINGS,
            theme_plugin: THEME_PLUGIN_DIR,
        }
    }
}
