//! T10a (and T10b) step zero: what the real Claude Code CLI supports. **One single place**: the
//! constants below are the defaults; the tests change them through [`Compat`]. The outcomes to verify
//! by hand, with the exact command, are in the README of `tauri/` (section `Passo zero`).

/// Point 1: `--settings <file>` with a `hooks` block works in interactive mode too.
/// Fallback (`false`): no `--settings`, no capture (the placeholder stays) and pause on silence.
pub const HOOKS_VIA_SETTINGS: bool = true;

/// Point 2: the user's hooks stay active next to those of `--settings` (they add up).
/// If it were not true Cortex would turn off your hooks: then `false`, and back to point 1's fallback.
pub const USER_HOOKS_KEPT: bool = true;

/// Point 3: interactive `claude --resume <id>` resumes a session born with `-p`. The spec has no
/// fallback: with `false` «Continue in terminal» of an already started chat answers `notAvailable` and
/// the chat stays a chat (chats never started open anyway, with `--session-id`).
pub const RESUME_FROM_PRINT: bool = true;

/// Point 4: `--resume <id>` works when launched from a folder (worktree) other than the one where the
/// session was born. Fallback (`false`, the default until verified): an already started chat moving to
/// a new Session restarts «with a summary» (new Claude session in the worktree); the old chat stays as
/// it was.
pub const RESUME_ACROSS_WORKTREES: bool = false;

/// Point 5 (T10b): `--settings` accepts `"theme": "light-ansi" | "dark-ansi"` for a single run (without
/// storing it in the user's configuration). On according to the documentation (`theme` entry of
/// settings-reference); to verify by hand. Fallback (`false`): no `theme`, Claude uses its own theme
/// and Cortex changes only the terminal's ANSI palette.
/// Turned off by the user with Settings › Terminal › «Claude uses the theme colors».
pub const THEME_VIA_SETTINGS: bool = true;

/// Point 6 (T10b): a custom Claude theme loadable without writing to `~/.claude` (a Cortex plugin with
/// `--plugin-dir` and `"theme": "custom:cortex:<slug>"`), redefining the user message background.
/// **Off**: the format is not verified. Fallback in use: xterm decorations on the `❯ ` lines (see
/// `src/terminal/marks.ts`). When on, the plugin format is in `claude_session/theme.rs` (to be
/// confirmed first, see README).
pub const THEME_PLUGIN_DIR: bool = false;

/// The outcomes in use (defaults from the constants; the tests change them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compat {
    /// Hooks injected with `--settings` (points 1 and 2 together).
    pub hooks: bool,
    pub resume_from_print: bool,
    pub resume_across_worktrees: bool,
    /// Point 5: `theme` in the `--settings` file.
    pub theme_via_settings: bool,
    /// Point 6: Claude's theme brought by a Cortex plugin (`--plugin-dir`).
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
