// Aspetto di CodeMirror dalle variabili dei temi (Chiaro/Scuro, TeamSystem, SacredSpace): nessun
// colore scritto qui, l'editor cambia col tema del progetto come il resto del riquadro.

import { HighlightStyle } from '@codemirror/language'
import { EditorView } from '@codemirror/view'
import { tags as t } from '@lezer/highlight'

export const cortexTheme = EditorView.theme({
  '&': { height: '100%', color: 'var(--fg)', backgroundColor: 'transparent', fontSize: 'var(--md-size, 15px)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--text-font, var(--ui-font))', lineHeight: 'var(--md-leading, 1.65)', overflow: 'auto' },
  '.cm-content': { caretColor: 'var(--accent)', padding: '20px 0 40vh', maxWidth: 'var(--read)', margin: '0 auto' },
  '.cm-line': { padding: '0 28px' },
  '.cm-cursor': { borderLeftColor: 'var(--accent)', borderLeftWidth: '2px' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': { backgroundColor: 'color-mix(in srgb, var(--accent) 22%, transparent)' },
  '.cm-gutters': { backgroundColor: 'transparent', color: 'var(--muted)', border: 'none' },
  '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--fg)' },
})

/** Il codice: monospazio, a tutta larghezza, numeri di riga. */
export const codeTheme = EditorView.theme({
  '.cm-scroller': { fontFamily: 'var(--mono-font)', fontSize: '12.5px', lineHeight: '1.6' },
  '.cm-content': { maxWidth: 'none', margin: '0', padding: '14px 0 30vh' },
  '.cm-line': { padding: '0 16px 0 8px' },
  '.cm-gutters': { paddingLeft: '10px' },
})

/** Sorgente: il markdown com'è, monospazio. */
export const sourceTheme = EditorView.theme({
  '.cm-scroller': { fontFamily: 'var(--mono-font)', fontSize: '13px' },
})

/** Colori della sintassi markdown (si vedono in Sorgente e in Live sulla riga del cursore). */
export const markdownHighlight = HighlightStyle.define([
  { tag: t.heading, fontWeight: '650' },
  { tag: t.strong, fontWeight: '650' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: t.link, color: 'var(--accent)' },
  { tag: t.url, color: 'var(--muted)' },
  { tag: t.monospace, fontFamily: 'var(--mono-font)', fontSize: '0.9em' },
  { tag: [t.processingInstruction, t.meta, t.contentSeparator], color: 'var(--muted)' },
  { tag: t.quote, color: 'var(--muted)' },
])
