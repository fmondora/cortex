// T19b: the note editor's font (Settings › Appearance), monospaced by default. Two CSS variables on the
// root, `--editor-font` and `--editor-size`, read by the editor's theme (`cmTheme.ts`): a change applies
// at once to every open editor, which then measures its lines again. No bundled font: the system's
// `ui-monospace` (SF Mono on macOS), Menlo, SF Mono, or a family the user types.

import { allEditors } from '../state/files'

export const DEFAULT_EDITOR_FONT = 'ui-monospace'
export const DEFAULT_EDITOR_FONT_SIZE = 14
export const EDITOR_FONT_SIZE_RANGE = [11, 24] as const
/** The presets of Settings › Appearance (anything else is a custom family). */
export const EDITOR_FONT_PRESETS = ['ui-monospace', 'Menlo', 'SF Mono'] as const

const FALLBACK = 'ui-monospace, "SF Mono", SFMono-Regular, Menlo, Consolas, monospace'

/** The CSS `font-family` for a family name: always ending in the monospaced fallbacks. */
export function editorFontStack(name: string | null | undefined): string {
  // A family name only: no quotes, separators or CSS punctuation from a typed value.
  const n = (name ?? '')
    .replace(/["'\\;:{}<>()]/g, '')
    .replace(/\s+/g, ' ')
    .trim()
  if (!n || n === DEFAULT_EDITOR_FONT) return FALLBACK
  if (n === 'monospace') return 'monospace'
  return `"${n}", ${FALLBACK}`
}

export function clampEditorFontSize(n: number | null | undefined): number {
  if (typeof n !== 'number' || !Number.isFinite(n)) return DEFAULT_EDITOR_FONT_SIZE
  const [lo, hi] = EDITOR_FONT_SIZE_RANGE
  return Math.min(hi, Math.max(lo, Math.round(n)))
}

/** Sets the variables and has every open editor measure its lines again (heights changed). */
export function applyEditorFont(font: string | null | undefined, size: number | null | undefined, root: HTMLElement = document.documentElement) {
  const family = editorFontStack(font)
  const px = `${clampEditorFontSize(size)}px`
  if (root.style.getPropertyValue('--editor-font') === family && root.style.getPropertyValue('--editor-size') === px) return
  root.style.setProperty('--editor-font', family)
  root.style.setProperty('--editor-size', px)
  for (const h of allEditors()) (h.view as { requestMeasure?: () => void } | undefined)?.requestMeasure?.()
}
