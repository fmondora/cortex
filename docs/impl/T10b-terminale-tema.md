# T10b: the terminal takes the theme, and you find your messages

*Implementation spec, rev. 1, 6 Dec 2026. Common rules: `00-regole-comuni.md`. Depends on T10a: the `--settings` file of the Claude terminals, the hooks and step zero. Francesco's request: «far prendere al terminale le caratteristiche del tema, non il font ma i colori» (“make the terminal take the theme's features: not the font, the colors”), «portare i colori della shell vicini a quelli del tema: oggi faccio confusione a capire e trovare i messaggi che ho scritto io» (“bring the shell's colors close to the theme's: today I get confused telling apart and finding the messages I wrote”).*

*The UI was Italian at the time; the labels below are given in English (see `tauri/UI.md`, glossary).*

## Goal

1. **The terminal takes the theme's colors** (not the font): ANSI palette, contrast, outline, and Claude's TUI in ANSI mode.
2. **In the terminal you immediately find what you wrote**, in the shell and in Claude, and you can choose whether the colors follow the theme.

## Out of scope

The terminal font (stays in Settings › Terminal). A color-by-color editor. Writing in `~/.claude` (themes, settings) or in the user's shell files.

## 1. The terminal takes the theme

### Starting state

`xtermTheme` (`tauri/src/terminal/registry.ts`) takes from the theme only the background (`--term-bg`), text (`--fg`), cursor and selection (`--accent`). The ANSI palette is xterm's standard one, which reads badly on light themes. The font stays as it is: Settings › Terminal decides it.

### To do

- **16-color ANSI palette from the theme**, recomputed at every theme or variant change as today. Starting mapping (*default, changeable*):
  - black = `ink`, white = `surface`;
  - red = `danger`, green = `success`, yellow = `warning`, blue = `info`, magenta = `accent`, cyan = `wikilinkForeground` (or a lighter `info`);
  - «bright» versions: the same color, lighter on dark themes and darker on light themes;
  - grays = `ink2`/`ink3`.
  - An imported theme can declare its own `terminal` key with the 16 colors, which wins over the mapping.
- **Minimum contrast**: xterm's `minimumContrastRatio` at 4.5. It also corrects the RGB colors written directly by programs.
- **Outline**: inner padding from the theme's spacing, radius from `radii`, scrollbar and header colors from the theme, link color (OSC 8 and recognized URLs) from `accent`.
- **Claude's TUI.** From the documentation (code.claude.com/docs/en/settings-reference, `theme` entry, and /terminal-config):
  - Claude Code's `dark` and `light` themes use their own colors, which the ANSI palette does not touch;
  - the `dark-ansi` and `light-ansi` themes use «only your terminal's ANSI color palette»;
  - `--settings` applies keys for a single run, without touching `~/.claude/settings.json`.
  - So the Claude terminals Cortex opens add `"theme": "light-ansi"` or `"dark-ansi"`, according to Cortex's effective variant, to the same `--settings` file as the hooks (T10a). This way Claude takes the theme's colors.
  - A switch in Settings › Terminal: «Claude uses the theme colors», on by default. Off, Claude uses the user's theme.
  - If you change the variant while a terminal is alive, Claude's theme does not change until Reopen. The ANSI palette changes immediately instead, so the change shows anyway.
  - Using `theme` inside `--settings` is not a documented example: it is point 5 of T10a's step zero.

## 2. Finding your messages in the terminal

Francesco: «faccio confusione a capire e trovare i messaggi che ho scritto io» (“I get confused telling apart and finding the messages I wrote”). Today in Claude's TUI your message (`❯ …`) and the answer have the same color. In the shell, the commands get lost in the output.

### Adjustable colors

- Settings › Terminal › **Colors**:
  - «From the theme» (default): part 1;
  - «Classic»: today's xterm palette.
- Next to it, a preview of the 16 colors on the theme's background and a sample line with prompt, output, error and your message.
- An imported theme can redefine the colors with the `terminal` key (part 1). There is no color-by-color editor in T10b.

### Marks on your lines

- **Shell (zsh, bash, fish).** Integration with the OSC 133 sequences (prompt start, command start, command end with exit code), as other terminals do.
  - Cortex injects it at startup without touching the user's files. For zsh a `ZDOTDIR` in `<data>/shell-integration/` loads the user's files **first** (`.zshenv`, `.zprofile`, `.zshrc`, `.zlogin` from the original `ZDOTDIR` or from `$HOME`) and then adds its own `precmd`/`preexec`. For bash `--rcfile` with the same scheme, for fish `--init-command`.
  - Every command line has a bar on the left in the `accent` color, with xterm decorations. A command that exited with an error has a `danger` bar.
  - A switch in Settings › Terminal, on by default. If the integration does not load (exotic shell, a configuration that overrides it), the terminal works as today, without marks.
- **Claude.** Two ways. The first one T10a's step zero confirms becomes the one used, and the second stays as a fallback.
  1. **Claude theme with the user message background.** Claude Code's custom themes are based on a starting theme (`"base": "light-ansi"`) and redefine single colors (code.claude.com/docs/en/terminal-config, «Create a custom theme»). If the user message color is among the redefinable colors, Cortex brings **its own** theme, with the user message on a faint band of `accent`. The theme must be loaded without writing in `~/.claude/themes`: for example as a Cortex plugin with `--plugin-dir` and `"theme": "custom:cortex:<slug>"` in `--settings`. Whether a plugin loaded this way can bring a theme, and which colors can be redefined, is point 6 of T10a's step zero.
  2. **Fallback: xterm decorations** on the lines Claude prints as the user message (prefix `❯ ` at the start of the line, outside the input box at the bottom), with the same `accent` bar as the shell. It is a heuristic tied to the TUI's look: it switches itself off if in a terminal it finds no line after a `UserPromptSubmit` (T10a hook), and the README says so.
- **Navigation:** ⌘↑ / ⌘↓ jump to your previous or next command or message (xterm markers, scrolling with the line at the top). It works in both cases. In the terminal's search bar, an «only mine» filter.

## Fake CLI

T10a's, plus:
- a mode that prints `❯ <text>` lines as the user message after every line received;
- with `FAKE_CLAUDE_NO_ECHO=1` it does not print them (for the fallback that switches itself off).

## Acceptance criteria

1. **Palette.** For every included theme, light and dark, the 16 ANSI colors have contrast ≥ 4.5 on the background, except the black and white that equal the background color (vitest test on `xtermTheme`). A `terminal` key in an imported theme wins over the mapping. `minimumContrastRatio` = 4.5. «Classic» restores xterm's palette.
2. **Claude's theme.** The argv of a Claude terminal contains `--settings` with `"theme"` equal to `light-ansi` or `dark-ansi` according to the effective variant, and no `theme` if the switch is off. Shells and other agents get no `--settings`. If step zero confirmed point 6, `"theme": "custom:cortex:<slug>"` and the theme plugin from the bundle, without files written under the fake `HOME`.
3. **Shell.** `/bin/zsh` with a fake `HOME` that has its own `.zshrc` (which sets a variable): the variable is there (the user's files were loaded), and after `echo a` and `false` there are two markers, the second with an error. No file in `HOME` is created or changed. A user `ZDOTDIR` already set is respected. Switch off: no integration, no marker.
4. **Claude, fallback.** With the fake, the `❯ ` lines have the decoration. With `FAKE_CLAUDE_NO_ECHO=1` the fallback switches itself off after the first `UserPromptSubmit` without lines.
5. **Navigation.** ⌘↑/⌘↓ go to the markers in the right order; the «only mine» filter finds only lines with a marker.
6. **vitest.** Color preview in Settings; switches; labels from the glossary (the T9 test stays green).
7. **Smoke `CORTEX_SMOKE=terminal-theme`** (data and `HOME` in `/tmp`): opens `/bin/zsh`, writes `echo a` and `false`, prints `{"smoke":"ok","ansi16":true,"marks":2,"errorMarks":1,"homeUntouched":true}` and exits with 0.
8. The T0–T10a smokes stay green. Standard verification of `00-regole-comuni.md`.

## Risks

- **Theme via `--settings`** inferred from the documentation: step zero, and fallback to the palette only.
- **Shell integration**: zsh's load order is delicate. The user's files first, then Cortex. Never overwrite the user's `precmd`: add to them. A configuration that breaks the integration must leave a working terminal, without marks.
- **The `❯ ` heuristic** for Claude: it depends on the TUI. It switches itself off, and Claude's theme (way 1) is the real solution.
- **Minimum contrast** that alters colors a program chose on purpose: the price of readability; with «Classic» you go back to pure xterm.

## Release and processes

As in T10a. If the Release bundle is in use, build in `src-tauri/target/release-t10b/`.
