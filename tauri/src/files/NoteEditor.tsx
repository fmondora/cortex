// Note editor (CodeMirror 6), loaded on demand and preloaded when the Files tab opens. The live text
// lives here: the store reads `getText()` only when it saves. The modes (Live, Source, Reading)
// switch a Compartment, without recreating the editor or losing undo/redo. T19a: the same note may be
// open in two panes; each pane has its own editor (own scroll, cursor, undo) and every user change is
// replayed into the other ones, so they show one document (one `DocState`, one save path).
// T19b: links resolve against the area's notes (`links.ts`) and open in the editor's pane; the text is
// never rewritten by the editor (the file stays byte-stable, `files/doc.rs` keeps the line endings).

import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { markdown, markdownLanguage } from '@codemirror/lang-markdown'
import { syntaxHighlighting } from '@codemirror/language'
import { Annotation, Compartment, EditorSelection, EditorState, Transaction, type Extension } from '@codemirror/state'
import { drawSelection, EditorView, highlightActiveLine, keymap, lineNumbers } from '@codemirror/view'
import { useEffect, useRef } from 'react'
import { docKey, editorOf, editorsOf, registerEditor, rememberView, useFiles, viewOf, type EditorHandle, type NoteMode } from '../state/files'
import { codeHighlight } from './codeHighlight'
import { jumpRange, useJump, type JumpTarget } from './jump'
import { codeTheme, cortexTheme, markdownHighlight, sourceTheme } from './cmTheme'
import { frontMatter, resolveHref, resolveWikilink, treeIndex, wikiLinks } from './links'
import { linkContext, linksChanged, livePreview, type LinkContext } from './live'
import { useWork } from '../state/work'

/** Changes coming from disk: not the user's, they do not dirty the note. */
const external = Annotation.define<boolean>()
/** T19a: a change replayed from another editor of the same note (already counted there). */
const mirrored = Annotation.define<boolean>()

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

/** A note's initial state (exported for the first-frame bench). */
export function noteState(text: string, mode: NoteMode, readOnly: boolean, modeSlot: Compartment, extra: Extension = [], selection?: { anchor: number; head: number }): EditorState {
  const clamp = (n: number) => Math.min(Math.max(n, 0), text.length)
  return EditorState.create({
    doc: text,
    selection: selection ? EditorSelection.single(clamp(selection.anchor), clamp(selection.head)) : undefined,
    extensions: [
      history(),
      drawSelection(),
      keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
      markdown({ base: markdownLanguage, extensions: [wikiLinks, frontMatter] }),
      syntaxHighlighting(markdownHighlight),
      EditorView.lineWrapping,
      cortexTheme,
      modeSlot.of(modeExtensions(mode, readOnly)),
      extra,
    ],
  })
}

/** Links of the note `path` in the area `projectId`: resolved against the area's tree, opened in the pane. */
export function noteLinks(projectId: string, path: string): LinkContext {
  const idx = () => treeIndex(useFiles.getState().trees[projectId])
  return {
    wikilink: (target) => resolveWikilink(target, idx()),
    href: (href) => resolveHref(href, path, idx()),
    open: (to, newTab) => {
      useFiles.getState().openFile(projectId, to, false, { newTab })
      useWork.getState().setPane(projectId, 'files')
    },
  }
}

/** A code file's initial state: read-only, line numbers, light highlighting. */
export function codeState(text: string, path: string): EditorState {
  return EditorState.create({
    doc: text,
    extensions: [lineNumbers(), drawSelection(), keymap.of(defaultKeymap), cortexTheme, codeTheme, codeHighlight(path), EditorView.editable.of(false), EditorState.readOnly.of(true)],
  })
}

/** T18c: the cursor on the search match, scrolled to the middle. */
export function applyJump(view: EditorView, t: JumpTarget) {
  const r = jumpRange(view.state.doc.toString(), t)
  if (!r) return
  view.dispatch({ selection: EditorSelection.single(r.from, r.to), effects: EditorView.scrollIntoView(r.from, { y: 'center' }) })
  // Where the view put the reader, for the tests and the smoke (the editor's own state says it too).
  const host = view.dom.parentElement
  if (host) host.dataset.jumped = view.state.sliceDoc(r.from, r.to) || `line ${view.state.doc.lineAt(r.from).number}`
}

/** Applies the pending jump for `key` once the view exists (and every new one after). */
function useJumpTo(key: string, view: React.RefObject<EditorView | null>) {
  const target = useJump((s) => s.targets[key])
  useEffect(() => {
    if (!target || !view.current) return
    applyJump(view.current, target)
    useJump.getState().done(key, target.seq)
  }, [key, target, view])
}

export function NoteEditor({ projectId, path, text, mode, readOnly }: { projectId: string; path: string; text: string; mode: NoteMode; readOnly: boolean }) {
  const host = useRef<HTMLDivElement>(null)
  const viewRef = useRef<EditorView | null>(null)
  const modeSlot = useRef(new Compartment())
  const key = docKey(projectId, path)
  // The initial text only matters at creation: later, reloads go through `replace`.
  const latest = useRef(text)
  latest.current = text

  useEffect(() => {
    if (!host.current) return
    let seq = 0
    // A moved note (rename, external mv) arrives with the previous editor still attached to the new
    // path: start from its text, not from the one read at opening. A note coming back to its tab
    // (T16a) starts from its draft, else from the last text read or written (`base`): the content
    // read at opening is stale after a save.
    const d = useFiles.getState().docs[key]
    const start = editorOf(key)?.getText() ?? d?.draft ?? (d?.content ? d.base : latest.current)
    // T18c: a search result opens at its match, not where the reader was.
    const saved = useJump.getState().targets[key] ? undefined : viewOf(key)
    const view = new EditorView({
      parent: host.current,
      state: noteState(
        start,
        mode,
        readOnly,
        modeSlot.current,
        [
          linkContext.of(noteLinks(projectId, path)),
          EditorView.updateListener.of((u) => {
            if (!u.docChanged) return
            const own = u.transactions.filter((tr) => tr.docChanged && !tr.annotation(external) && !tr.annotation(mirrored))
            if (!own.length) return
            // The same note in another pane: the same changes there, not counted twice.
            for (const peer of editorsOf(key)) {
              if (peer === handle || peer.closed) continue
              const pv = peer.view as EditorView | undefined
              if (!pv) continue
              for (const tr of own) pv.dispatch({ changes: tr.changes, annotations: [mirrored.of(true), Transaction.addToHistory.of(false)] })
            }
            seq++
            useFiles.getState().edited(key)
          }),
        ],
        saved,
      ),
    })
    viewRef.current = view
    // Back where the reader was: now (the height map already has its estimate) and once more after
    // the first measure, if the first try was clamped.
    if (saved?.scrollTop) {
      view.scrollDOM.scrollTop = saved.scrollTop
      if (view.scrollDOM.scrollTop < saved.scrollTop - 1)
        view.requestMeasure({ read: () => null, write: () => void (view.scrollDOM.scrollTop = saved.scrollTop) })
    }
    const handle: EditorHandle = {
      getText: () => view.state.doc.toString(),
      replace: (t) => {
        const cur = view.state.doc
        if (cur.length === t.length && cur.toString() === t) return
        const head = Math.min(view.state.selection.main.head, t.length)
        view.dispatch({ changes: { from: 0, to: cur.length, insert: t }, selection: { anchor: head }, annotations: external.of(true) })
      },
      seq: () => seq,
      view,
    }
    const unregister = registerEditor(key, handle)
    return () => {
      unregister()
      // A note that was closed or discarded (no longer in the store) is not remembered.
      const sel = view.state.selection.main
      if (useFiles.getState().docs[key]) rememberView(key, { anchor: sel.anchor, head: sel.head, scrollTop: view.scrollDOM.scrollTop })
      useFiles.getState().detach(key, view.state.doc.toString())
      view.destroy()
      viewRef.current = null
    }
    // The editor is created once per note; mode and read-only change in the Compartment.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key])

  useEffect(() => {
    viewRef.current?.dispatch({ effects: modeSlot.current.reconfigure(modeExtensions(mode, readOnly)) })
  }, [mode, readOnly])

  // The area's notes changed (a note created, renamed, deleted): links are resolved again.
  const tree = useFiles((s) => s.trees[projectId])
  useEffect(() => {
    viewRef.current?.dispatch({ effects: linksChanged.of(null) })
  }, [tree])

  useJumpTo(key, viewRef)

  return <div ref={host} className={`note-editor h-full min-h-0 mode-${mode}`} data-testid="note-editor" data-path={path} />
}

export function CodeView({ path, text, jumpKey }: { path: string; text: string; jumpKey?: string }) {
  const host = useRef<HTMLDivElement>(null)
  const viewRef = useRef<EditorView | null>(null)
  useEffect(() => {
    if (!host.current) return
    const view = new EditorView({ parent: host.current, state: codeState(text, path) })
    viewRef.current = view
    return () => {
      viewRef.current = null
      view.destroy()
    }
  }, [path, text])
  useJumpTo(jumpKey ?? '', viewRef)
  return <div ref={host} className="code-view h-full min-h-0" data-testid="code-view" data-path={path} />
}

export default NoteEditor
