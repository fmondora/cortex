// Editor delle note (CodeMirror 6), caricato a richiesta e precaricato quando si apre la scheda
// File. Il testo vivo sta qui: lo store legge `getText()` solo quando salva. Le modalità (Live,
// Sorgente, Lettura) cambiano un Compartment, senza ricreare l'editor né perdere annulla/ripeti.

import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { markdown, markdownLanguage } from '@codemirror/lang-markdown'
import { syntaxHighlighting } from '@codemirror/language'
import { Annotation, Compartment, EditorState, type Extension } from '@codemirror/state'
import { drawSelection, EditorView, highlightActiveLine, keymap, lineNumbers } from '@codemirror/view'
import { useEffect, useRef } from 'react'
import { docKey, editorOf, registerEditor, useFiles, type NoteMode } from '../state/files'
import { codeHighlight } from './codeHighlight'
import { codeTheme, cortexTheme, markdownHighlight, sourceTheme } from './cmTheme'
import { livePreview } from './live'

/** Le modifiche che arrivano dal disco: non sono dell'utente, non sporcano la nota. */
const external = Annotation.define<boolean>()

const live = livePreview(true)
const reading = livePreview(false)

export function modeExtensions(mode: NoteMode, readOnly: boolean): Extension {
  const editable = mode !== 'read' && !readOnly
  return [
    mode === 'live' ? live : mode === 'read' ? reading : sourceTheme,
    EditorView.editable.of(editable),
    EditorState.readOnly.of(!editable),
    editable ? highlightActiveLine() : [],
  ]
}

/** Lo stato iniziale di una nota (esportato per il bench del primo fotogramma). */
export function noteState(text: string, mode: NoteMode, readOnly: boolean, modeSlot: Compartment, extra: Extension = []): EditorState {
  return EditorState.create({
    doc: text,
    extensions: [
      history(),
      drawSelection(),
      keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
      markdown({ base: markdownLanguage }),
      syntaxHighlighting(markdownHighlight),
      EditorView.lineWrapping,
      cortexTheme,
      modeSlot.of(modeExtensions(mode, readOnly)),
      extra,
    ],
  })
}

/** Lo stato iniziale di un file di codice: sola lettura, numeri di riga, evidenziazione leggera. */
export function codeState(text: string, path: string): EditorState {
  return EditorState.create({
    doc: text,
    extensions: [lineNumbers(), drawSelection(), keymap.of(defaultKeymap), cortexTheme, codeTheme, codeHighlight(path), EditorView.editable.of(false), EditorState.readOnly.of(true)],
  })
}

export function NoteEditor({ projectId, path, text, mode, readOnly }: { projectId: string; path: string; text: string; mode: NoteMode; readOnly: boolean }) {
  const host = useRef<HTMLDivElement>(null)
  const viewRef = useRef<EditorView | null>(null)
  const modeSlot = useRef(new Compartment())
  const key = docKey(projectId, path)
  // Il testo iniziale conta solo alla creazione: dopo, le ricariche passano da `replace`.
  const latest = useRef(text)
  latest.current = text

  useEffect(() => {
    if (!host.current) return
    let seq = 0
    // Una nota spostata (rinomina, mv esterno) arriva con l'editor di prima ancora agganciato al
    // nuovo percorso: si riparte dal suo testo, non da quello letto all'apertura.
    const start = editorOf(key)?.getText() ?? useFiles.getState().docs[key]?.draft ?? latest.current
    const view = new EditorView({
      parent: host.current,
      state: noteState(
        start,
        mode,
        readOnly,
        modeSlot.current,
        EditorView.updateListener.of((u) => {
          if (!u.docChanged || u.transactions.every((tr) => tr.annotation(external))) return
          seq++
          useFiles.getState().edited(key)
        }),
      ),
    })
    viewRef.current = view
    const unregister = registerEditor(key, {
      getText: () => view.state.doc.toString(),
      replace: (t) => {
        const cur = view.state.doc
        if (cur.length === t.length && cur.toString() === t) return
        const head = Math.min(view.state.selection.main.head, t.length)
        view.dispatch({ changes: { from: 0, to: cur.length, insert: t }, selection: { anchor: head }, annotations: external.of(true) })
      },
      seq: () => seq,
      view,
    })
    return () => {
      unregister()
      const text = view.state.doc.toString()
      useFiles.getState().detach(key, text, seq > 0)
      view.destroy()
      viewRef.current = null
    }
    // L'editor nasce una volta per nota; modalità e sola lettura cambiano nel Compartment.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key])

  useEffect(() => {
    viewRef.current?.dispatch({ effects: modeSlot.current.reconfigure(modeExtensions(mode, readOnly)) })
  }, [mode, readOnly])

  return <div ref={host} className={`note-editor h-full min-h-0 mode-${mode}`} data-testid="note-editor" data-path={path} />
}

export function CodeView({ path, text }: { path: string; text: string }) {
  const host = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!host.current) return
    const view = new EditorView({ parent: host.current, state: codeState(text, path) })
    return () => view.destroy()
  }, [path, text])
  return <div ref={host} className="code-view h-full min-h-0" data-testid="code-view" data-path={path} />
}

export default NoteEditor
