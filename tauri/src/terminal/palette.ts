// T10b §1: il terminale prende i colori del tema (non il carattere). Funzioni pure, testate.
//
// - Palette ANSI a 16 colori dalla corrispondenza con i colori del tema (*default, modificabile*):
//   rosso = danger, verde = success, giallo = warning, blu = info, magenta = accent, ciano =
//   wikilinkForeground (o info schiarito), grigi = ink2/ink3. Nero e bianco: inchiostro e superficie,
//   il più scuro dei due è il nero (sui temi chiari è ink, come dice la spec; sui temi scuri si
//   scambiano, altrimenti il «bianco» dei programmi sparirebbe sullo sfondo).
// - Versioni «bright»: lo stesso colore, più chiaro sui temi scuri e più scuro sui temi chiari.
// - Ogni colore, tranne quello fra nero e bianco che ha il colore dello sfondo, ha contrasto ≥ 4,5
//   sullo sfondo del terminale; xterm poi corregge anche i colori RGB scritti dai programmi
//   (`minimumContrastRatio`).
// - Un tema personalizzato può dichiarare la chiave `terminal` (i 16 colori): vince.
// - «Classici»: la palette di xterm, senza correzioni.
//
// I valori dei temi incorporati sono quelli di `themes/themes.css` (sfondo del terminale `--term-bg`,
// testo `--fg`, accento, errore `--del-fg`…); giallo, blu e ciano, che il CSS non ha, sono scelti qui
// sulla stessa tavolozza (`--tok-num`, `--tok-type`, `--bot-*`).

import type { ColorToken, DesignTokens } from '../ipc/types'
import { cssColor } from '../themes/custom'
import type { Look, Mode } from '../themes/theme'

export type TerminalColors = 'theme' | 'classic'

/** Il contrasto minimo di xterm con i colori del tema (con «Classici» resta 1: xterm puro). */
export const MIN_CONTRAST = 4.5

export const ANSI_KEYS = [
  'black',
  'red',
  'green',
  'yellow',
  'blue',
  'magenta',
  'cyan',
  'white',
  'brightBlack',
  'brightRed',
  'brightGreen',
  'brightYellow',
  'brightBlue',
  'brightMagenta',
  'brightCyan',
  'brightWhite',
] as const
export type AnsiKey = (typeof ANSI_KEYS)[number]
export type Ansi16 = Record<AnsiKey, string>

/** La palette predefinita di xterm 6 (`DEFAULT_ANSI_COLORS`, prime 16 voci): «Classici». */
export const CLASSIC_ANSI: Ansi16 = {
  black: '#2e3436',
  red: '#cc0000',
  green: '#4e9a06',
  yellow: '#c4a000',
  blue: '#3465a4',
  magenta: '#75507b',
  cyan: '#06989a',
  white: '#d3d7cf',
  brightBlack: '#555753',
  brightRed: '#ef2929',
  brightGreen: '#8ae234',
  brightYellow: '#fce94f',
  brightBlue: '#729fcf',
  brightMagenta: '#ad7fa8',
  brightCyan: '#34e2e2',
  brightWhite: '#eeeeec',
}

/** I colori del tema che servono al terminale, tutti `#rrggbb`. */
export type TermBase = {
  /** Sfondo del terminale (`--term-bg`). */
  background: string
  /** Testo (`--fg`, l'inchiostro). */
  foreground: string
  /** Superficie (`--bg`). */
  surface: string
  ink2: string
  ink3: string
  accent: string
  danger: string
  success: string
  warning: string
  info: string
  cyan: string
}

/** I temi incorporati, chiaro e scuro (valori di themes.css). */
export const BUILT_IN_BASE: Record<Look, Record<Mode, TermBase>> = {
  cortex: {
    light: { background: '#f1efea', foreground: '#1f1d1a', surface: '#fbfaf8', ink2: '#67625a', ink3: '#8a847a', accent: '#5250cc', danger: '#9b2424', success: '#17603a', warning: '#a3561b', info: '#2a6f97', cyan: '#1d7480' },
    dark: { background: '#121110', foreground: '#ecebe7', surface: '#1a1918', ink2: '#a7a298', ink3: '#7c776f', accent: '#9b9afc', danger: '#f6a9a9', success: '#8fe3b4', warning: '#f0b27a', info: '#8cc8ea', cyan: '#7fd6d0' },
  },
  teamsystem: {
    light: { background: '#f6f6f6', foreground: '#282a36', surface: '#ffffff', ink2: '#6b6f76', ink3: '#8a8f96', accent: '#3065ab', danger: '#bc0d6d', success: '#006b31', warning: '#a56300', info: '#1462ad', cyan: '#0a7fb0' },
    dark: { background: '#0f1117', foreground: '#edeff3', surface: '#14161e', ink2: '#98a1b0', ink3: '#6f7889', accent: '#63bbe8', danger: '#f38ab9', success: '#92d050', warning: '#f8ad3e', info: '#7ec4ee', cyan: '#6ad5c8' },
  },
  // SacredSpace è solo inchiostro: nero, bianco, grigi e accento restano inchiostro; rosso, verde,
  // giallo, blu e ciano sono toni spenti, perché un diff o un errore si devono ancora distinguere.
  sacredspace: {
    light: { background: '#f2f2f2', foreground: '#000000', surface: '#ffffff', ink2: '#6b6b6b', ink3: '#8a8a8a', accent: '#000000', danger: '#8b1e1e', success: '#1e5e2e', warning: '#7a5200', info: '#1e4b8b', cyan: '#1e6670' },
    dark: { background: '#141414', foreground: '#ffffff', surface: '#000000', ink2: '#a8a8a8', ink3: '#7a7a7a', accent: '#ffffff', danger: '#e89a9a', success: '#9ad0a5', warning: '#e0c07a', info: '#9ab8e8', cyan: '#8fd0d0' },
  },
}

/* ---------- Colori ---------- */

type Rgb = [number, number, number]

export function parseHex(c: string): Rgb | null {
  const m = /^#([0-9a-f]{6})$/i.exec(c.trim())
  if (!m) return null
  const n = parseInt(m[1], 16)
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
}

const toHex = ([r, g, b]: Rgb) => `#${[r, g, b].map((x) => Math.round(Math.min(255, Math.max(0, x))).toString(16).padStart(2, '0')).join('')}`

/** `a` mescolato a `b`, con quota `share` di `a` (come `color-mix(in srgb, a share, b)`). */
export function mix(a: string, b: string, share: number): string {
  const x = parseHex(a)
  const y = parseHex(b)
  if (!x || !y) return a
  return toHex([0, 1, 2].map((i) => x[i] * share + y[i] * (1 - share)) as Rgb)
}

export function luminance(c: string): number {
  const rgb = parseHex(c)
  if (!rgb) return 0
  const [r, g, b] = rgb.map((v) => {
    const s = v / 255
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

/** Il rapporto di contrasto WCAG fra due colori. */
export function contrast(a: string, b: string): number {
  const x = luminance(a)
  const y = luminance(b)
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}

const isDark = (bg: string) => luminance(bg) < 0.18

/** Il colore spinto verso il bianco (sfondo scuro) o il nero (sfondo chiaro) fino al contrasto. */
export function ensureContrast(c: string, bg: string, ratio = MIN_CONTRAST): string {
  if (contrast(c, bg) >= ratio) return c
  const target = isDark(bg) ? '#ffffff' : '#000000'
  for (let step = 1; step <= 20; step++) {
    const next = mix(target, c, step / 20)
    if (contrast(next, bg) >= ratio) return next
  }
  return target
}

/** «Bright»: più chiaro sui temi scuri, più scuro sui temi chiari. */
const brighter = (c: string, dark: boolean) => (dark ? mix('#ffffff', c, 0.3) : mix('#000000', c, 0.22))

/* ---------- Palette ---------- */

/** I 16 colori dalla corrispondenza (più l'eventuale `terminal` di un tema personalizzato). */
export function ansiFromBase(base: TermBase, mode: Mode, override: Partial<Ansi16> = {}): Ansi16 {
  const dark = mode === 'dark'
  const bg = base.background
  const ok = (c: string) => ensureContrast(c, bg)
  // Nero e bianco: inchiostro e superficie, il più scuro è il nero. Quello col colore dello sfondo
  // (bianco sui temi chiari, nero sugli scuri) resta com'è: è lì per i fondi, non per il testo.
  const black = dark ? base.surface : ok(base.foreground)
  const white = dark ? ok(base.foreground) : base.surface
  const colors = { red: base.danger, green: base.success, yellow: base.warning, blue: base.info, magenta: base.accent, cyan: base.cyan }
  const out = {
    black,
    white,
    brightBlack: ok(dark ? base.ink3 : base.ink2),
    brightWhite: ok(dark ? brighter(base.foreground, true) : base.ink3),
  } as Ansi16
  for (const [k, c] of Object.entries(colors)) {
    out[k as AnsiKey] = ok(c)
    out[`bright${k[0].toUpperCase()}${k.slice(1)}` as AnsiKey] = ok(brighter(c, dark))
  }
  for (const k of ANSI_KEYS) {
    const o = override[k]
    if (o && parseHex(o)) out[k] = o.toLowerCase()
  }
  return out
}

/** Un colore `#rrggbb` da un token (i `system:` fissi di macOS compresi), o null. */
function hexOf(t: ColorToken | undefined, mode: Mode): string | null {
  const c = cssColor(t, mode)
  return c && parseHex(c) ? c : null
}

/** La base di un tema personalizzato: i suoi colori, e quelli di Cortex dove non dice niente. */
export function customBase(t: DesignTokens, mode: Mode): TermBase {
  const fb = BUILT_IN_BASE.cortex[mode]
  const c = (k: string) => hexOf(t.colors[k], mode)
  const surface = c('surface') ?? fb.surface
  const ink = c('ink') ?? fb.foreground
  const info = c('info') ?? fb.info
  return {
    // Come `--term-bg` in custom.ts: 5% d'inchiostro sulla superficie.
    background: c('surface') ? mix(ink, surface, 0.05) : fb.background,
    foreground: ink,
    surface,
    ink2: c('ink2') ?? fb.ink2,
    ink3: c('ink3') ?? fb.ink3,
    accent: c('accent') ?? fb.accent,
    danger: c('danger') ?? fb.danger,
    success: c('success') ?? fb.success,
    warning: c('warning') ?? fb.warning,
    info,
    cyan: c('wikilinkForeground') ?? mix('#ffffff', info, mode === 'dark' ? 0.25 : 0.15),
  }
}

/** I colori `terminal` di un tema personalizzato nella variante (solo quelli validi). */
export function customAnsi(t: DesignTokens, mode: Mode): Partial<Ansi16> {
  const out: Partial<Ansi16> = {}
  for (const k of ANSI_KEYS) {
    const c = hexOf(t.terminal?.[k], mode)
    if (c) out[k] = c
  }
  return out
}

/** Un tema risolto (incorporato o personalizzato) come lo vede il terminale. */
export type ThemeRef = { look: Look; mode: Mode; tokens?: DesignTokens | null }

export type TerminalLook = {
  base: TermBase
  ansi: Ansi16
  minimumContrastRatio: number
  /** Le barrette dei segni e i link: accento ed errore del tema, `#rrggbb`. */
  accent: string
  danger: string
}

/** Tutto ciò che il terminale prende dal tema, per «Dal tema» o «Classici». */
export function terminalLook(r: ThemeRef, colors: TerminalColors = 'theme'): TerminalLook {
  const base = r.tokens ? customBase(r.tokens, r.mode) : BUILT_IN_BASE[r.look][r.mode]
  if (colors === 'classic') return { base, ansi: { ...CLASSIC_ANSI }, minimumContrastRatio: 1, accent: base.accent, danger: base.danger }
  const ansi = ansiFromBase(base, r.mode, r.tokens ? customAnsi(r.tokens, r.mode) : {})
  return { base, ansi, minimumContrastRatio: MIN_CONTRAST, accent: ensureContrast(base.accent, base.background, 3), danger: ansi.red }
}

/** Il tema di xterm: sfondo, testo, cursore, selezione, scrollbar e i 16 colori. */
export function xtermThemeOf(l: TerminalLook) {
  const { base } = l
  return {
    background: base.background,
    foreground: base.foreground,
    cursor: base.accent,
    cursorAccent: base.background,
    selectionBackground: `${base.accent}4d`,
    scrollbarSliderBackground: `${base.ink3}55`,
    scrollbarSliderHoverBackground: `${base.ink3}88`,
    scrollbarSliderActiveBackground: `${base.ink2}aa`,
    overviewRulerBorder: base.background,
    ...l.ansi,
  }
}
