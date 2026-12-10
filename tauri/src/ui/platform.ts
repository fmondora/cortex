// T27d (I28): the one place in the UI that knows the system. The platform comes from Rust once, in the
// boot info (`platform`: absent on macOS, `windows` on Windows), before the first render.
//
// - Shortcuts: the command modifier is ⌘ (`metaKey`) on macOS and Ctrl (`ctrlKey`) elsewhere; shortcuts
//   that use it exclude the other one (⌃ on macOS, the Windows key elsewhere). Their text keeps the
//   macOS glyphs on macOS and reads «Ctrl+Shift+F» elsewhere.
// - Paths: `/` on macOS (a name may contain `\`); `/` and `\` on Windows.

export type Platform = 'macos' | 'windows' | 'linux'

let current: Platform = 'macos'

/** Set once at start-up from the boot info (tests set it too). Unknown or absent: macOS. */
export function setPlatform(p: string | null | undefined): void {
  current = p === 'windows' || p === 'linux' ? p : 'macos'
}

export const platform = (): Platform => current
const mac = () => current === 'macos'
const windows = () => current === 'windows'

type Mods = { metaKey: boolean; ctrlKey: boolean }

/** The command modifier is down: ⌘ on macOS, Ctrl elsewhere. */
export const modKey = (e: Mods): boolean => (mac() ? e.metaKey : e.ctrlKey)
/** The other modifier is down (⌃ on macOS, the Windows key elsewhere): a ⌘ shortcut excludes it. */
export const otherModKey = (e: Mods): boolean => (mac() ? e.ctrlKey : e.metaKey)
/** Either modifier (the shortcuts that already took both: ⌘B or Ctrl+B, ⌘P or Ctrl+P …). */
export const anyModKey = (e: Mods): boolean => e.metaKey || e.ctrlKey
/** The command modifier for a synthetic key or mouse event (the smokes). */
export const modKeyInit = (): Partial<Mods> => (mac() ? { metaKey: true } : { ctrlKey: true })

/**
 * A shortcut as the UI writes it: on macOS the text as it is (⌘P, ⇧⌘F, ⌥⌘\); elsewhere each run of
 * modifier glyphs becomes «Ctrl+», «Alt+», «Shift+» in that order (Ctrl+P, Ctrl+Shift+F, Ctrl+Alt+\).
 */
export function shortcutText(text: string): string {
  if (mac()) return text
  return text.replace(/[⌃⌥⇧⌘]+/g, (run) =>
    (run.includes('⌘') || run.includes('⌃') ? 'Ctrl+' : '') + (run.includes('⌥') ? 'Alt+' : '') + (run.includes('⇧') ? 'Shift+' : ''),
  )
}

/* ---------- Paths ---------- */

/** The parts of a path, split on its separators (as `split('/')` on macOS). */
export const splitPath = (p: string): string[] => (windows() ? p.split(/[\\/]/) : p.split('/'))
/** The index of the last separator, -1 if none. */
export const lastSepIndex = (p: string): number => (windows() ? Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\')) : p.lastIndexOf('/'))
/** The path has a separator. */
export const hasSep = (p: string): boolean => lastSepIndex(p) >= 0
/** The last part (the whole path without a separator). */
export const pathBase = (p: string): string => p.slice(lastSepIndex(p) + 1)
/** What comes before the last separator, `''` without one. */
export const pathDir = (p: string): string => (hasSep(p) ? p.slice(0, lastSepIndex(p)) : '')
/** Parts joined with `/` (Windows takes it too; relative paths from Rust use it). Empty parts skipped. */
export const joinPath = (...parts: string[]): string => parts.filter((x) => x !== '').join('/')
