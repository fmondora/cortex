// I temi del prototipo, come li risolve l'app Swift (ThemeResolver): prima il tema del progetto,
// poi quello dell'app. Chiaro e scuro: per Cortex sono il tema stesso; TeamSystem e SacredSpace
// hanno una variante chiara e una scura, che segue la «Variante» globale.

export type ThemeId = 'system' | 'light' | 'dark' | 'teamsystem' | 'sacredspace'
export type Variant = 'auto' | 'light' | 'dark'
export type Look = 'cortex' | 'teamsystem' | 'sacredspace'
export type Mode = 'light' | 'dark'
export type Resolved = { id: ThemeId; look: Look; mode: Mode }

export const THEMES: { id: ThemeId; name: string; hint: string }[] = [
  { id: 'system', name: 'Come il sistema', hint: 'Chiaro o scuro, come macOS' },
  { id: 'light', name: 'Chiaro', hint: 'Cortex, carta calda' },
  { id: 'dark', name: 'Scuro', hint: 'Cortex, di sera' },
  { id: 'teamsystem', name: 'TeamSystem', hint: 'Roboto, blu di marca, piatto' },
  { id: 'sacredspace', name: 'SacredSpace', hint: 'Jost e Garamond, solo inchiostro' },
]

export const themeName = (id: ThemeId) => THEMES.find((t) => t.id === id)?.name ?? id

export function resolveTheme(id: ThemeId, variant: Variant, prefersDark: boolean): Resolved {
  if (id === 'light' || id === 'dark') return { id, look: 'cortex', mode: id }
  if (id === 'system') return { id, look: 'cortex', mode: prefersDark ? 'dark' : 'light' }
  const mode: Mode = variant === 'auto' ? (prefersDark ? 'dark' : 'light') : variant
  return { id, look: id, mode }
}

/** Gli attributi da mettere su un contenitore perché prenda il tema. */
export const themeAttrs = (r: Pick<Resolved, 'look' | 'mode'>) => ({ 'data-look': r.look, 'data-mode': r.mode })

/** Come si chiama la variante scura in ciascun tema. */
export const variantLabels = (look: Look): Record<Variant, string> =>
  look === 'sacredspace'
    ? { auto: 'Come il sistema', light: 'Carta', dark: 'Inversa' }
    : { auto: 'Come il sistema', light: 'Chiara', dark: 'Scura' }
