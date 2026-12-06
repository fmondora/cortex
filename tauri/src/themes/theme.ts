// Temi: come l'app Swift (ThemeResolver), prima il tema del progetto, poi quello dell'app, poi
// `system`. Un id che non si sa disegnare (sconosciuto, o personalizzato senza token validi) si
// salta. Un tema personalizzato (T3) si disegna sul look Cortex con le sue variabili (custom.ts).
// `system` è Cortex Chiaro/Scuro; TeamSystem e SacredSpace hanno la variante chiara e scura.
// La «Variante» globale (auto/chiara/scura) vale per tutti.

import type { Variant } from '../ipc/types'

export type BuiltInThemeId = 'system' | 'teamsystem' | 'sacredspace'
export type Look = 'cortex' | 'teamsystem' | 'sacredspace'
export type Mode = 'light' | 'dark'
export type Resolved = { id: string; look: Look; mode: Mode; custom?: true }

export const BUILT_IN: { id: BuiltInThemeId; name: string; hint: string }[] = [
  { id: 'system', name: 'Light and Dark', hint: 'Cortex, warm paper or evening' },
  { id: 'teamsystem', name: 'TeamSystem', hint: 'Roboto, brand blue, flat' },
  { id: 'sacredspace', name: 'SacredSpace', hint: 'Jost and Garamond, ink only' },
]

export const isBuiltIn = (id: string | null | undefined): id is BuiltInThemeId => BUILT_IN.some((t) => t.id === id)

/** Il tema da usare: progetto > app > `system`. `custom`: gli id dei temi personalizzati disegnabili. */
export function effectiveThemeId(projectThemeId: string | null | undefined, appThemeId: string | null | undefined, custom: readonly string[] = []): string {
  for (const id of [projectThemeId, appThemeId]) if (isBuiltIn(id) || (id && custom.includes(id))) return id
  return 'system'
}

export function resolveTheme(id: string, variant: Variant, prefersDark: boolean): Resolved {
  const mode: Mode = variant === 'auto' ? (prefersDark ? 'dark' : 'light') : variant
  if (isBuiltIn(id)) return { id, look: id === 'system' ? 'cortex' : id, mode }
  return { id, look: 'cortex', mode, custom: true }
}

/** Gli attributi che fanno prendere il tema a un contenitore (vedi themes.css e custom.ts). */
export const themeAttrs = (r: Pick<Resolved, 'look' | 'mode'> & Partial<Pick<Resolved, 'id' | 'custom'>>) =>
  r.custom ? { 'data-look': r.look, 'data-mode': r.mode, 'data-theme': r.id } : { 'data-look': r.look, 'data-mode': r.mode }

/** Come si chiamano le varianti in ciascun tema. */
export const variantLabels = (look: Look): Record<Variant, string> =>
  look === 'sacredspace' ? { auto: 'Auto', light: 'Paper', dark: 'Inverse' } : { auto: 'Auto', light: 'Light', dark: 'Dark' }

/** Il nome da mostrare di un id di tema (incorporato o personalizzato). */
export function themeName(id: string, custom: { id: string; name: string }[] = []): string {
  return BUILT_IN.find((t) => t.id === id)?.name ?? custom.find((t) => t.id === id)?.name ?? id
}

/** Le cinque schede del selettore: «Come il sistema», Chiaro, Scuro, TeamSystem, SacredSpace. */
export type ThemeChoice = { key: string; name: string; hint: string; themeId: string; variant?: Variant }

export const THEME_CHOICES: ThemeChoice[] = [
  { key: 'auto', name: 'Same as the system', hint: 'Light or dark, like macOS', themeId: 'system', variant: 'auto' },
  { key: 'light', name: 'Light', hint: 'Cortex, warm paper', themeId: 'system', variant: 'light' },
  { key: 'dark', name: 'Dark', hint: 'Cortex, for the evening', themeId: 'system', variant: 'dark' },
  { key: 'teamsystem', name: 'TeamSystem', hint: 'Roboto, brand blue', themeId: 'teamsystem' },
  { key: 'sacredspace', name: 'SacredSpace', hint: 'Jost and Garamond', themeId: 'sacredspace' },
]

/** Quale scheda è scelta per queste impostazioni. */
export function selectedChoice(themeId: string, variant: Variant, custom: readonly string[] = []): string {
  const id = effectiveThemeId(null, themeId, custom)
  return id === 'system' ? variant : custom.includes(id) ? `custom:${id}` : id
}
