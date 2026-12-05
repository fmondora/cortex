// Temi personalizzati (Themes/<id>.json, schema di DesignTokens.swift): i token diventano le
// variabili CSS del tema Cortex, limitate a `[data-theme="<id>"]` e alla variante chiara/scura.
// I colori `system:` con un valore fisso su macOS (red, blue, …) prendono quel valore; quelli
// semantici (secondary, separator, windowBackground, …) lasciano il colore di Cortex sotto.

import type { ColorToken, DesignTokens } from '../ipc/types'
import type { Mode } from './theme'

/** I colori di sistema di macOS (chiaro, scuro), quelli che hanno un valore fisso. */
const SYSTEM: Record<string, [string, string]> = {
  red: ['#ff3b30', '#ff453a'],
  orange: ['#ff9500', '#ff9f0a'],
  yellow: ['#ffcc00', '#ffd60a'],
  green: ['#28cd41', '#32d74b'],
  mint: ['#00c7be', '#63e6e2'],
  teal: ['#59adc4', '#6ac4dc'],
  cyan: ['#55bef0', '#5ac8f5'],
  blue: ['#007aff', '#0a84ff'],
  indigo: ['#5856d6', '#5e5ce6'],
  purple: ['#af52de', '#bf5af2'],
  pink: ['#ff2d55', '#ff375f'],
  brown: ['#a2845e', '#ac8e68'],
  gray: ['#8e8e93', '#98989d'],
  white: ['#ffffff', '#ffffff'],
  black: ['#000000', '#000000'],
  link: ['#0068da', '#419cff'],
}

const hexRgb = (hex: string): [number, number, number] | null => {
  const m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(hex)
  if (!m) return null
  const n = parseInt(m[1], 16)
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
}

/** Il colore CSS di un token in una variante, o null se resta quello di Cortex. */
export function cssColor(t: ColorToken | undefined, mode: Mode): string | null {
  if (!t) return null
  const raw = mode === 'dark' ? (t.dark ?? t.light) : t.light
  let hex: string | null = null
  let alpha: number | null = null
  if (raw.startsWith('system:')) {
    const name = raw.slice(7)
    if (name === 'clear') return 'transparent'
    const fixed = SYSTEM[name]
    if (!fixed) return null
    hex = fixed[mode === 'dark' ? 1 : 0]
  } else {
    hex = raw.slice(0, 7)
    if (raw.length === 9) alpha = parseInt(raw.slice(7), 16) / 255
  }
  if (t.opacity !== null) alpha = (alpha ?? 1) * t.opacity
  const rgb = hexRgb(hex)
  if (!rgb) return null
  if (alpha === null || alpha >= 1) return hex.toLowerCase()
  return `rgb(${rgb.join(' ')} / ${Math.round(alpha * 1000) / 1000})`
}

/** Testo leggibile sopra l'accento: bianco o quasi nero, secondo la luminanza. */
export function onColor(hex: string): string {
  const rgb = hexRgb(hex)
  if (!rgb) return '#ffffff'
  const [r, g, b] = rgb.map((c) => {
    const s = c / 255
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.45 ? '#16151f' : '#ffffff'
}

/** Un nome di carattere sicuro nel CSS: solo lettere, cifre, spazi, `.`, `_`, `-` (niente a capo, virgolette o graffe). */
export const fontName = (f: string) => f.replace(/[^\p{L}\p{N} ._-]/gu, '').replace(/\s+/g, ' ').trim().slice(0, 80)
const quote = (f: string) => (/^[\w-]+$/.test(f) ? f : `"${f}"`)
const BASE_UI = 'system-ui, -apple-system, "SF Pro Text", "Segoe UI", Roboto, "Helvetica Neue", sans-serif'

/** Le variabili di una variante (chiara o scura). */
export function themeVars(t: DesignTokens, mode: Mode): Record<string, string> {
  const c = (k: string) => cssColor(t.colors[k], mode)
  const v: Record<string, string> = {}
  const set = (name: string, value: string | null) => value && (v[name] = value)
  const accent = c('accent')
  set('--accent', accent)
  set('--ring', accent)
  if (accent && !accent.startsWith('rgb')) v['--on-accent'] = onColor(accent)
  const surface = c('surface')
  set('--bg', surface)
  set('--panel', surface)
  set('--fg', c('ink'))
  set('--muted', c('ink2') ?? (v['--fg'] ? 'color-mix(in srgb, var(--fg) 62%, var(--bg))' : null))
  set('--line', c('rule') ?? (surface ? 'color-mix(in srgb, var(--fg) 12%, var(--bg))' : null))
  if (surface) {
    v['--side'] = 'color-mix(in srgb, var(--fg) 4%, var(--bg))'
    v['--term-bg'] = 'color-mix(in srgb, var(--fg) 5%, var(--bg))'
  }
  set('--bubble', c('surfaceMuted') ?? (surface ? 'color-mix(in srgb, var(--fg) 7%, var(--bg))' : null))
  set('--run', c('success'))
  set('--del-fg', c('danger'))
  return v
}

/** Variabili che non dipendono dalla variante: carattere e raggi. */
export function sharedVars(t: DesignTokens): Record<string, string> {
  const v: Record<string, string> = {}
  const fam = fontName(t.typography.family ?? '')
  if (fam && fam.toLowerCase() !== 'system') {
    const stack = [fam, ...(t.typography.fallbackFamilies ?? [])]
      .map((f) => fontName(f ?? ''))
      .filter(Boolean)
      .map(quote)
      .join(', ')
    v['--ui-font'] = `${stack}, ${BASE_UI}`
    v['--display-font'] = v['--ui-font']
    v['--text-font'] = v['--ui-font']
  }
  const r = t.radii
  v['--radius-xs'] = `${r.xs}px`
  v['--radius-sm'] = `${r.sm}px`
  v['--radius-md'] = `${r.md}px`
  v['--radius-lg'] = `${r.md}px`
  v['--radius-xl'] = `${r.lg}px`
  v['--radius-2xl'] = `${r.lg}px`
  v['--radius-3xl'] = `${Math.min(r.pill, 24)}px`
  return v
}

const block = (sel: string, vars: Record<string, string>) =>
  `${sel} {\n${Object.entries(vars)
    .map(([k, x]) => `  ${k}: ${x};`)
    .join('\n')}\n}`

/** Il CSS di un tema: tre blocchi, più specifici di quelli di `themes.css` (stesso look Cortex sotto). */
export function customThemeCss(t: DesignTokens): string {
  const id = t.id.replace(/[^\w-]/g, '')
  const base = `[data-look][data-theme="${id}"]`
  return [block(base, sharedVars(t)), block(`${base}[data-mode="light"]`, themeVars(t, 'light')), block(`${base}[data-mode="dark"]`, themeVars(t, 'dark'))].join('\n')
}
