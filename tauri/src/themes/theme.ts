// Temi: come l'app Swift (ThemeResolver), prima il tema del progetto, poi quello dell'app, poi
// `system`. Un id che non si sa disegnare (sconosciuto, o personalizzato prima di T3) si salta.
// `system` è Cortex Chiaro/Scuro; TeamSystem e SacredSpace hanno la variante chiara e scura.
// La «Variante» globale (auto/chiara/scura) vale per tutti.

import type { Variant } from '../ipc/types'

export type BuiltInThemeId = 'system' | 'teamsystem' | 'sacredspace'
export type Look = 'cortex' | 'teamsystem' | 'sacredspace'
export type Mode = 'light' | 'dark'
export type Resolved = { id: BuiltInThemeId; look: Look; mode: Mode }

export const BUILT_IN: { id: BuiltInThemeId; name: string; hint: string }[] = [
  { id: 'system', name: 'Chiaro e Scuro', hint: 'Cortex, carta calda o di sera' },
  { id: 'teamsystem', name: 'TeamSystem', hint: 'Roboto, blu di marca, piatto' },
  { id: 'sacredspace', name: 'SacredSpace', hint: 'Jost e Garamond, solo inchiostro' },
]

export const isBuiltIn = (id: string | null | undefined): id is BuiltInThemeId => BUILT_IN.some((t) => t.id === id)

/** Il tema da usare: progetto > app > `system`. */
export function effectiveThemeId(projectThemeId: string | null | undefined, appThemeId: string | null | undefined): BuiltInThemeId {
  for (const id of [projectThemeId, appThemeId]) if (isBuiltIn(id)) return id
  return 'system'
}

export function resolveTheme(id: BuiltInThemeId, variant: Variant, prefersDark: boolean): Resolved {
  const mode: Mode = variant === 'auto' ? (prefersDark ? 'dark' : 'light') : variant
  return { id, look: id === 'system' ? 'cortex' : id, mode }
}

/** Gli attributi che fanno prendere il tema a un contenitore (vedi themes.css). */
export const themeAttrs = (r: Pick<Resolved, 'look' | 'mode'>) => ({ 'data-look': r.look, 'data-mode': r.mode })

/** Come si chiamano le varianti in ciascun tema. */
export const variantLabels = (look: Look): Record<Variant, string> =>
  look === 'sacredspace' ? { auto: 'Auto', light: 'Carta', dark: 'Inversa' } : { auto: 'Auto', light: 'Chiara', dark: 'Scura' }

/** Il nome da mostrare di un id di tema (incorporato o personalizzato). */
export function themeName(id: string, custom: { id: string; name: string }[] = []): string {
  return BUILT_IN.find((t) => t.id === id)?.name ?? custom.find((t) => t.id === id)?.name ?? id
}

/** Le cinque schede del selettore: «Come il sistema», Chiaro, Scuro, TeamSystem, SacredSpace. */
export type ThemeChoice = { key: string; name: string; hint: string; themeId: BuiltInThemeId; variant?: Variant }

export const THEME_CHOICES: ThemeChoice[] = [
  { key: 'auto', name: 'Come il sistema', hint: 'Chiaro o scuro, come macOS', themeId: 'system', variant: 'auto' },
  { key: 'light', name: 'Chiaro', hint: 'Cortex, carta calda', themeId: 'system', variant: 'light' },
  { key: 'dark', name: 'Scuro', hint: 'Cortex, di sera', themeId: 'system', variant: 'dark' },
  { key: 'teamsystem', name: 'TeamSystem', hint: 'Roboto, blu di marca', themeId: 'teamsystem' },
  { key: 'sacredspace', name: 'SacredSpace', hint: 'Jost e Garamond', themeId: 'sacredspace' },
]

/** Quale scheda è scelta per queste impostazioni. */
export function selectedChoice(themeId: string, variant: Variant): string {
  const id = effectiveThemeId(null, themeId)
  return id === 'system' ? variant : id
}
