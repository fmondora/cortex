// CodeMirror look from the theme variables (Light/Dark, TeamSystem, SacredSpace): no color written
// here, the editor follows the project's theme like the rest of the pane. T19b: notes are written in a
// monospaced font, `--editor-font` / `--editor-size` from Settings › Appearance (`editorFont.ts`), in
// every mode; headings stand out by weight and size, still monospaced.

import { HighlightStyle } from '@codemirror/language'
import { EditorView } from '@codemirror/view'
import { tags as t } from '@lezer/highlight'

export const cortexTheme = EditorView.theme({
  '&': { height: '100%', color: 'var(--fg)', backgroundColor: 'transparent', fontSize: 'var(--editor-size, 14px)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--editor-font, var(--mono-font))', lineHeight: '1.6', overflow: 'auto' },
  '.cm-content': { caretColor: 'var(--accent)', padding: '20px 0 40vh', maxWidth: 'var(--read)', margin: '0 auto' },
  '.cm-line': { padding: '0 28px' },
  '.cm-cursor': { borderLeftColor: 'var(--accent)', borderLeftWidth: '2px' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': { backgroundColor: 'color-mix(in srgb, var(--accent) 22%, transparent)' },
  '.cm-gutters': { backgroundColor: 'transparent', color: 'var(--muted)', border: 'none' },
  '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--fg)' },
})

/** Code: monospace, full width, line numbers. */
export const codeTheme = EditorView.theme({
  '.cm-scroller': { fontFamily: 'var(--mono-font)', fontSize: '12.5px', lineHeight: '1.6' },
  '.cm-content': { maxWidth: 'none', margin: '0', padding: '14px 0 30vh' },
  '.cm-line': { padding: '0 16px 0 8px' },
  '.cm-gutters': { paddingLeft: '10px' },
})

/** Source: the markdown as it is (same font as Live and Reading; headings at text size, see `index.css`). */
export const sourceTheme = EditorView.theme({})

/** Markdown syntax colors (visible in Source and in Live on the cursor's line). */
export const markdownHighlight = HighlightStyle.define([
  { tag: t.heading, fontWeight: '650' },
  { tag: t.strong, fontWeight: '650' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: t.link, color: 'var(--accent)' },
  { tag: t.url, color: 'var(--muted)' },
  { tag: t.monospace, fontFamily: 'inherit' },
  { tag: [t.processingInstruction, t.meta, t.contentSeparator], color: 'var(--muted)' },
  { tag: t.quote, color: 'var(--muted)' },
])
