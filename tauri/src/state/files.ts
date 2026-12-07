// Files tab state (T4): trees per project, open folders, recents, the file in the pane and the one
// next to the chat, the open notes. A note's live text lives **in the editor** (CodeMirror): here there
// are only the base read from disk, the hash and the state (modified, conflict, vanished). No copy of
// the text at every key: it is read from the editor when saving.
//
// Decisions as in `NoteDocument.swift`: autosave ~1 s after the last key; text identical to the disk
// is not written (Rust decides); an external change is reloaded silently if there are no local
// changes, otherwise it is a conflict the user decides (Reload / Keep mine / Save as copy); a vanished
// file stays in the editor and is recreated only on request.

import { create } from 'zustand'
import type { IpcClient } from '../ipc/client'
import type { CortexError, FileContent, FilesChanged, FileTree, TextFormat } from '../ipc/types'
import { baseName, dirName } from '../files/tree'
import * as tabs from '../files/tabs'
import { P as PHRASES } from '../ui/labels'
import type { NoteTab, SavedTabs, TabItem, TabStrip } from '../files/tabs'

export type NoteMode = 'live' | 'source' | 'read'

export const AUTOSAVE_MS = 1000
const RECENTS = 10

export type DocState = {
  /** Stable identity of the note: it stays if the note changes path (rename, external `mv`). */
  uid: number
  projectId: string
  path: string
  content: FileContent | null
  loading: boolean
  error: string | null
  /** Grows when the editor's text must be replaced with the disk's. */
  revision: number
  /** Hash of the last content read or written: the base for conflicts. */
  hash: string | null
  format: TextFormat
  /** Text of the last read or write, with `\n`: to know whether there are local changes. */
  base: string
  /** Changes not yet on disk (state for the user). */
  dirty: boolean
  saving: boolean
  conflict: boolean
  missing: boolean
  saveError: string | null
  /** Unsaved text of an editor that closed (conflict or error): the next one picks it up. */
  draft: string | null
}

/** What to do after a disk event (port of `NoteDocument.reaction`). */
export type DiskObservation = 'missing' | 'unchanged' | 'changed'
export type DiskReaction = 'none' | 'reload' | 'conflict' | 'markMissing' | 'restored'

export function diskReaction(obs: DiskObservation, unsaved: boolean, markedMissing: boolean): DiskReaction {
  if (obs === 'missing') return markedMissing ? 'none' : 'markMissing'
  if (obs === 'unchanged') return markedMissing ? 'restored' : 'none'
  return unsaved ? 'conflict' : 'reload'
}

/* ---------- The editor that owns the live text (one per note) ---------- */

export type EditorHandle = {
  getText(): string
  /** Replaces the text (reload from disk) without marking the note as modified. */
  replace(text: string): void
  /** Grows at every user edit: tells whether the text changed during a save. */
  seq(): number
  view?: unknown
}

const editors = new Map<string, EditorHandle>()
export const docKey = (projectId: string, path: string) => `${projectId}:${path}`
export const editorOf = (key: string) => editors.get(key)

/** T16a: where the reader was in a note (kept when its tab is left, restored when it comes back). */
export type NoteView = { anchor: number; head: number; scrollTop: number }
const views = new Map<string, NoteView>()
export const rememberView = (key: string, v: NoteView) => void views.set(key, v)
export const viewOf = (key: string) => views.get(key)
/** For the tests: no remembered positions. */
export const clearViews = () => views.clear()

/** Attaches the editor; returns the function that detaches it (only if it is still the same one). */
export function registerEditor(key: string, h: EditorHandle): () => void {
  editors.set(key, h)
  return () => {
    if (editors.get(key) === h) editors.delete(key)
  }
}

const normalize = (t: string) => (t.includes('\r') ? t.replace(/\r\n?/g, '\n') : t)
const msgOf = (e: unknown) => (e as CortexError)?.message ?? String(e)
const DEFAULT_FORMAT: TextFormat = { encoding: 'utf8', bom: false, newline: 'lf' }

type FilesState = {
  api: IpcClient | null
  trees: Record<string, FileTree>
  treeErrors: Record<string, string | null>
  expanded: Record<string, Set<string>>
  recents: Record<string, string[]>
  /** The file open in the pane, per project: always the active tab's path (null: no tab or «New tab»). */
  open: Record<string, string | null>
  /** T16a: the Notes pane's tabs, per project. */
  tabs: Record<string, TabStrip>
  /** A tab whose close needs an answer (Save / Discard / Cancel), per project: the tab id. */
  closeAsk: Record<string, number | null>
  /** A short hint in the tab strip («unpin it first»), per project. */
  tabHint: Record<string, string | null>
  /** The file open next to the chat, per project. */
  side: Record<string, string | null>
  /** Width of the side pane (fraction of the width). */
  sideWidth: number
  docs: Record<string, DocState>
  mode: NoteMode
  quickOpen: boolean
  /** Folder to show in the file browser (from the breadcrumbs). */
  browseDir: Record<string, string | null>
  /** Error of the last action (new note, rename). */
  actionError: string | null

  setApi(api: IpcClient): void
  loadTree(projectId: string): Promise<void>
  setExpanded(projectId: string, f: (cur: Set<string>) => Set<string>): void
  /** Opens a file in the pane (or next to the chat). In the pane it follows the tab rules. */
  openFile(projectId: string, path: string, beside?: boolean, opts?: { newTab?: boolean }): void
  /** T18a: a read-only knowledge item (memory, chat, Session, MCP server) in the tab strip, by the same
   *  rules as a note. It has no editor and no save path. */
  openItem(projectId: string, item: TabItem, opts?: { newTab?: boolean }): void
  /** ⌘T: an empty tab. */
  newTab(projectId: string): void
  activateTab(projectId: string, index: number): void
  /** ⌘1–⌘9 (9 = the last one). */
  nthTab(projectId: string, n: number): void
  cycleTab(projectId: string, dir: 1 | -1): void
  moveTab(projectId: string, from: number, to: number): void
  setPinned(projectId: string, index: number, pinned: boolean): void
  /**
   * Closes a tab (the active one if `index` is missing). Pinned: only a hint. Unsaved: saved first;
   * if that is not possible (conflict, vanished file, error) the pane asks.
   */
  closeTab(projectId: string, index?: number): Promise<void>
  /** The answer to the question of `closeTab`. */
  resolveClose(projectId: string, choice: 'save' | 'discard' | 'cancel'): Promise<void>
  /** T16a restore: the saved tabs, without the ones whose file is gone. */
  restoreTabs(projectId: string, saved: SavedTabs, exists: (path: string) => boolean): void
  closeSide(projectId: string): void
  setSideWidth(w: number): void
  browse(projectId: string, dir: string | null): void
  loadDoc(projectId: string, path: string): Promise<void>
  edited(key: string): void
  save(key: string, text?: string): Promise<void>
  /** The editor closes: save at once, and if that is not possible the text stays as a draft. */
  detach(key: string, text: string): void
  reload(key: string): Promise<void>
  keepMine(key: string): Promise<void>
  recreate(key: string): Promise<void>
  saveAsCopy(key: string): Promise<void>
  onFilesChanged(e: FilesChanged): void
  setMode(mode: NoteMode): void
  setQuickOpen(open: boolean): void
  createNote(projectId: string, templateId: string, title: string, body: string, dir?: string): Promise<string | null>
  rename(projectId: string, path: string, newName: string): Promise<string | null>
  /**
   * On exit: waits for the saves in flight, saves the modified notes and, for those that cannot be
   * saved (conflict, vanished file, error), writes a recovery copy «Name (copy).md» next to the note
   * or in the project root, like Swift's `NoteDocument.close`.
   */
  flushAll(): Promise<void>
}

export const useFiles = create<FilesState>()((set, get) => {
  // Timers, saves in flight and pending requests go by identity (`uid`), not by path: a note that
  // changes path while saving continues on the new path.
  const timers = new Map<number, ReturnType<typeof setTimeout>>()
  const treeSeq: Record<string, number> = {}
  let nextUid = 1
  /** One save at a time per note; if another arrives meanwhile, it is redone after. */
  const again = new Set<number>()
  const inflight = new Map<number, Promise<void>>()
  /** A disk event that arrived during a save: recheck after. */
  const recheck = new Set<number>()
  const keyOf = (uid: number): string | null => {
    for (const [k, d] of Object.entries(get().docs)) if (d.uid === uid) return k
    return null
  }

  const patch = (key: string, p: Partial<DocState>) => {
    const d = get().docs[key]
    if (d) set({ docs: { ...get().docs, [key]: { ...d, ...p } } })
  }
  const cancelTimer = (key: string) => {
    const uid = get().docs[key]?.uid
    if (uid === undefined) return
    const t = timers.get(uid)
    if (t) clearTimeout(t)
    timers.delete(uid)
  }
  const schedule = (key: string) => {
    const uid = get().docs[key]?.uid
    if (uid === undefined) return
    cancelTimer(key)
    timers.set(
      uid,
      setTimeout(() => {
        timers.delete(uid)
        const k = keyOf(uid)
        if (k) void get().save(k)
      }, AUTOSAVE_MS),
    )
  }
  const currentText = (key: string): string | null => {
    const d = get().docs[key]
    return editors.get(key)?.getText() ?? d?.draft ?? null
  }
  const unsaved = (key: string) => {
    const d = get().docs[key]
    if (!d) return false
    if (!d.dirty && d.draft === null) return false
    const t = currentText(key)
    return t !== null && normalize(t) !== d.base
  }
  /** The disk content goes into the note *and* the editor (the caller already decided it may). */
  const apply = (key: string, c: FileContent) => {
    cancelTimer(key)
    const base = normalize(c.text ?? '')
    patch(key, {
      content: c,
      hash: c.hash,
      format: { encoding: c.encoding, bom: c.bom, newline: c.newline },
      base,
      dirty: false,
      conflict: false,
      missing: false,
      saveError: null,
      draft: null,
      error: null,
      revision: (get().docs[key]?.revision ?? 0) + 1,
    })
    editors.get(key)?.replace(c.text ?? '')
  }
  const addRecent = (projectId: string, path: string) => {
    const cur = get().recents[projectId] ?? []
    set({ recents: { ...get().recents, [projectId]: [path, ...cur.filter((p) => p !== path)].slice(0, RECENTS) } })
  }
  /** The note `from` now lives at `to`: same text, same editor, new path. */
  const relocate = (projectId: string, from: string, to: string) => {
    const k1 = docKey(projectId, from)
    const k2 = docKey(projectId, to)
    const docs = { ...get().docs }
    if (docs[k1]) {
      docs[k2] = { ...docs[k1], path: to, content: docs[k1].content ? { ...docs[k1].content!, path: to } : null }
      delete docs[k1]
    }
    const ed = editors.get(k1)
    if (ed) {
      editors.delete(k1)
      editors.set(k2, ed)
    }
    const view = views.get(k1)
    if (view) {
      views.delete(k1)
      views.set(k2, view)
    }
    const swap = (p: string | null | undefined) => (p === from ? to : (p ?? null))
    const strip = get().tabs[projectId]
    if (strip) set({ tabs: { ...get().tabs, [projectId]: tabs.renamed(strip, from, to) } })
    set({
      docs,
      open: { ...get().open, [projectId]: swap(get().open[projectId]) },
      side: { ...get().side, [projectId]: swap(get().side[projectId]) },
      recents: { ...get().recents, [projectId]: (get().recents[projectId] ?? []).map((p) => (p === from ? to : p)) },
    })
  }

  /* ---------- T16a: tabs ---------- */

  let nextTabId = 1
  const newId = () => nextTabId++
  /** The strip changes: `open` follows the active tab. */
  const commit = (projectId: string, strip: TabStrip) => {
    set({ tabs: { ...get().tabs, [projectId]: strip }, open: { ...get().open, [projectId]: tabs.activePath(strip) } })
  }
  const stripOf = (projectId: string): TabStrip => get().tabs[projectId] ?? tabs.EMPTY_STRIP
  /** Changes the user would lose if the note were replaced: edits, a draft, a conflict. */
  const holds = (projectId: string, path: string) => {
    const d = get().docs[docKey(projectId, path)]
    return !!d && (d.conflict || d.saving || unsaved(docKey(projectId, path)))
  }
  /** Leaving a note: its edits go to disk at once (switching note = flush, like Swift). */
  const flushLeaving = (projectId: string, path: string | null) => {
    if (!path) return
    const k = docKey(projectId, path)
    if (get().docs[k]?.dirty) void get().save(k)
  }
  /**
   * A note no tab and no side pane shows any more, with nothing unsaved: forgotten (reread next time).
   * Its editor may still be mounted for this render: `unsaved` reads its live text, and its `detach`
   * finds no note and does nothing.
   */
  const release = (projectId: string, path: string | null) => {
    if (!path) return
    if (stripOf(projectId).items.some((t) => t.path === path) || get().side[projectId] === path) return
    const k = docKey(projectId, path)
    const d = get().docs[k]
    if (!d || d.saving || d.conflict || d.missing || unsaved(k)) return
    cancelTimer(k)
    const docs = { ...get().docs }
    delete docs[k]
    views.delete(k)
    set({ docs })
  }
  const hintTimers: Record<string, ReturnType<typeof setTimeout>> = {}
  const hint = (projectId: string, text: string) => {
    clearTimeout(hintTimers[projectId])
    set({ tabHint: { ...get().tabHint, [projectId]: text } })
    hintTimers[projectId] = setTimeout(() => set({ tabHint: { ...get().tabHint, [projectId]: null } }), 2500)
  }
  const dropTab = (projectId: string, tab: NoteTab) => {
    commit(projectId, tabs.removeTab(stripOf(projectId), tab.id))
    set({ closeAsk: { ...get().closeAsk, [projectId]: null } })
    release(projectId, tab.path)
  }

  return {
    api: null,
    trees: {},
    treeErrors: {},
    expanded: {},
    recents: {},
    open: {},
    tabs: {},
    closeAsk: {},
    tabHint: {},
    side: {},
    sideWidth: 0.45,
    docs: {},
    mode: 'live',
    quickOpen: false,
    browseDir: {},
    actionError: null,

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    async loadTree(projectId) {
      const api = get().api
      if (!api) return
      const seq = (treeSeq[projectId] = (treeSeq[projectId] ?? 0) + 1)
      try {
        const t = await api.scanFiles(projectId)
        if (treeSeq[projectId] !== seq) return
        set({ trees: { ...get().trees, [projectId]: t }, treeErrors: { ...get().treeErrors, [projectId]: null } })
      } catch (e) {
        if (treeSeq[projectId] === seq) set({ treeErrors: { ...get().treeErrors, [projectId]: msgOf(e) } })
      }
    },

    setExpanded(projectId, f) {
      set({ expanded: { ...get().expanded, [projectId]: f(get().expanded[projectId] ?? new Set()) } })
    },

    openFile(projectId, path, beside = false, opts = {}) {
      addRecent(projectId, path)
      if (beside) {
        const prev = get().side[projectId]
        if (prev !== path) flushLeaving(projectId, prev ?? null)
        set({ side: { ...get().side, [projectId]: path } })
      } else {
        const strip = stripOf(projectId)
        const prev = tabs.activePath(strip)
        const next = tabs.placePath(strip, path, { newTab: opts.newTab, unsaved: (p) => holds(projectId, p), nextId: newId })
        if (!next.items.some((t) => t.path === path)) {
          hint(projectId, PHRASES.tooManyTabs)
          return
        }
        if (prev !== path) flushLeaving(projectId, prev)
        commit(projectId, next)
        // Notes that left the strip (replaced in their tab, or a tab closed to make room).
        for (const t of strip.items) if (t.path && t.path !== path && !next.items.some((x) => x.path === t.path)) release(projectId, t.path)
      }
      const k = docKey(projectId, path)
      if (!get().docs[k]) void get().loadDoc(projectId, path)
    },

    openItem(projectId, item, opts = {}) {
      const strip = stripOf(projectId)
      const prev = tabs.activePath(strip)
      const next = tabs.placeItem(strip, item, { newTab: opts.newTab, unsaved: (p) => holds(projectId, p), nextId: newId })
      if (!next.items.some((t) => t.item?.ref === item.ref)) {
        hint(projectId, PHRASES.tooManyTabs)
        return
      }
      flushLeaving(projectId, prev)
      commit(projectId, next)
      for (const t of strip.items) if (t.path && !next.items.some((x) => x.path === t.path)) release(projectId, t.path)
    },

    newTab(projectId) {
      const strip = stripOf(projectId)
      flushLeaving(projectId, tabs.activePath(strip))
      commit(projectId, tabs.addEmpty(strip, newId()))
    },

    activateTab(projectId, index) {
      const strip = stripOf(projectId)
      if (!strip.items[index] || index === strip.active) return
      flushLeaving(projectId, tabs.activePath(strip))
      commit(projectId, { ...strip, active: index })
    },

    nthTab(projectId, n) {
      const strip = stripOf(projectId)
      const next = tabs.nth(strip, n)
      if (next.active !== strip.active) get().activateTab(projectId, next.active)
    },

    cycleTab(projectId, dir) {
      const strip = stripOf(projectId)
      const next = tabs.cycled(strip, dir)
      if (next.active !== strip.active) get().activateTab(projectId, next.active)
    },

    moveTab(projectId, from, to) {
      commit(projectId, tabs.moveTab(stripOf(projectId), from, to))
    },

    setPinned(projectId, index, pinned) {
      commit(projectId, tabs.setPinned(stripOf(projectId), index, pinned))
    },

    async closeTab(projectId, index) {
      const strip = stripOf(projectId)
      const tab = strip.items[index ?? strip.active]
      if (!tab) return
      if (tab.pinned) {
        hint(projectId, PHRASES.pinnedTabHint)
        return
      }
      if (tab.path) {
        const k = docKey(projectId, tab.path)
        const d = get().docs[k]
        if (d) {
          await inflight.get(d.uid)
          const now = get().docs[k]
          if (now && unsaved(k) && !now.conflict && !now.missing) await get().save(k, currentText(k) ?? undefined)
          const after = get().docs[k]
          if (after && (after.conflict || unsaved(k))) {
            set({ closeAsk: { ...get().closeAsk, [projectId]: tab.id } })
            return
          }
        }
      }
      // The tab may have moved meanwhile: by identity.
      const still = stripOf(projectId).items.find((t) => t.id === tab.id)
      if (still) dropTab(projectId, still)
    },

    async resolveClose(projectId, choice) {
      const id = get().closeAsk[projectId]
      const tab = stripOf(projectId).items.find((t) => t.id === id)
      if (choice === 'cancel' || !tab) {
        set({ closeAsk: { ...get().closeAsk, [projectId]: null } })
        return
      }
      const k = tab.path ? docKey(projectId, tab.path) : null
      // Nothing left to write (the text is already gone): as Discard.
      if (choice === 'save' && k && currentText(k) !== null) {
        // Written over whatever is on disk (as «Keep mine»); if even this fails, the question stays.
        await get().keepMine(k)
        const d = get().docs[k]
        if (d && (d.conflict || d.saveError || unsaved(k))) return
        dropTab(projectId, tab)
        return
      }
      if (k) {
        cancelTimer(k)
        patch(k, { dirty: false, draft: null, conflict: false, saveError: null })
        // The editor that is closing must not save the discarded text.
        const d = get().docs[k]
        if (d && get().side[projectId] !== tab.path) {
          const docs = { ...get().docs }
          delete docs[k]
          views.delete(k)
          set({ docs })
        } else if (d) void get().reload(k)
      }
      dropTab(projectId, tab)
    },

    restoreTabs(projectId, saved, exists) {
      const restored = tabs.fromSaved(saved, exists, newId)
      // Tabs opened meanwhile (before the file checks came back) stay, after the restored ones, and the
      // one the user is on stays active.
      const mine = get().tabs[projectId]
      const strip = mine?.items.length && restored ? tabs.merged(restored, mine) : (restored ?? mine)
      if (!strip) {
        set({ tabs: { ...get().tabs, [projectId]: tabs.EMPTY_STRIP }, open: { ...get().open, [projectId]: null } })
        return
      }
      commit(projectId, strip)
      for (const t of strip.items) if (t.path) addRecent(projectId, t.path)
      const path = tabs.activePath(strip)
      if (path && !get().docs[docKey(projectId, path)]) void get().loadDoc(projectId, path)
    },

    closeSide(projectId) {
      const p = get().side[projectId]
      if (p) {
        const k = docKey(projectId, p)
        if (get().docs[k]?.dirty) void get().save(k)
      }
      set({ side: { ...get().side, [projectId]: null } })
    },

    setSideWidth(w) {
      set({ sideWidth: Math.min(0.7, Math.max(0.25, w)) })
    },

    browse(projectId, dir) {
      // From the breadcrumbs: the active tab goes back to the tree (a pinned one stays, a new tab
      // shows the folder). The note being left is saved at once.
      const strip = stripOf(projectId)
      const cur = tabs.activeTab(strip)
      flushLeaving(projectId, cur?.path ?? null)
      set({ browseDir: { ...get().browseDir, [projectId]: dir } })
      if (!cur) return
      // A pinned tab never changes note; one with unsaved changes keeps them in view.
      if (cur.pinned || (cur.path && holds(projectId, cur.path))) commit(projectId, tabs.addEmpty(strip, newId()))
      else {
        commit(projectId, { ...strip, items: strip.items.map((t, i) => (i === strip.active ? { id: t.id, path: null, pinned: t.pinned } : t)) })
        release(projectId, cur.path)
      }
    },

    async loadDoc(projectId, path) {
      const api = get().api
      const key = docKey(projectId, path)
      if (!api) return
      const existing = get().docs[key]
      set({
        docs: {
          ...get().docs,
          [key]: existing
            ? { ...existing, loading: true }
            : { uid: nextUid++, projectId, path, content: null, loading: true, error: null, revision: 0, hash: null, format: DEFAULT_FORMAT, base: '', dirty: false, saving: false, conflict: false, missing: false, saveError: null, draft: null },
        },
      })
      try {
        const c = await api.readFile(projectId, path)
        if (!get().docs[key]) return
        patch(key, { loading: false })
        apply(key, c)
      } catch (e) {
        patch(key, { loading: false, error: msgOf(e) })
      }
    },

    edited(key) {
      const d = get().docs[key]
      if (!d) return
      if (!d.dirty) patch(key, { dirty: true, saveError: null })
      if (!d.conflict) schedule(key)
    },

    async save(key, explicit) {
      const api = get().api
      const d = get().docs[key]
      if (!api || !d || !d.content?.note) return
      const uid = d.uid
      cancelTimer(key)
      if (d.conflict || d.missing) return
      if (d.saving) {
        again.add(uid)
        return inflight.get(uid)
      }
      const text = explicit ?? currentText(key)
      if (text === null) return
      const edStart = editors.get(key)
      const seq = edStart?.seq() ?? 0
      patch(key, { saving: true })
      const run = (async () => {
        try {
          const out = await api.writeNote(d.projectId, d.path, text, d.hash, d.format)
          // The note may have changed path meanwhile: continue where it is now.
          const k = keyOf(uid)
          const now = k ? get().docs[k] : undefined
          if (!k || !now) return
          const moved = k !== key
          if (moved && out.status !== 'saved' && out.status !== 'unchanged') {
            // Moved before the write: the text is not on disk, retry at the new path.
            patch(k, { saving: false, dirty: true })
            schedule(k)
            return
          }
          if (out.status === 'conflict') {
            patch(k, { saving: false, conflict: true })
            return
          }
          if (out.status === 'missing') {
            patch(k, { saving: false, missing: true })
            return
          }
          // With an editor, its text is the truth (the draft only matters once it closes). Without one
          // (its tab is away, T16a), a draft newer than what was written keeps the note unsaved.
          const ed = editors.get(k)
          const written = normalize(text)
          const draftLeft = now.draft !== null && normalize(now.draft) !== written ? now.draft : null
          // Same editor: its edit counter says it; another one (the tab came back meanwhile): its text.
          const dirty = ed ? (ed === edStart ? ed.seq() !== seq : normalize(ed.getText()) !== written) : draftLeft !== null
          patch(k, {
            saving: false,
            hash: out.hash,
            format: { ...now.format, encoding: out.encoding, bom: out.bom },
            base: written,
            dirty,
            saveError: null,
            draft: ed ? null : draftLeft,
          })
          if (dirty) schedule(k)
        } catch (e) {
          const k = keyOf(uid)
          if (k) patch(k, { saving: false, saveError: msgOf(e) })
        } finally {
          inflight.delete(uid)
          const k = keyOf(uid)
          if (k && get().docs[k]?.saving) patch(k, { saving: false })
          if (k && recheck.delete(uid)) void checkDisk(k)
          if (again.delete(uid) && k) await get().save(k)
        }
      })()
      inflight.set(uid, run)
      return run
    },

    detach(key, text) {
      const d = get().docs[key]
      if (!d) return
      // Decided by the text alone: an editor reopened on a draft whose save failed has no edits of its
      // own and no `dirty`, but its text is still not on disk.
      if (normalize(text) === d.base) {
        if (d.draft !== null) patch(key, { draft: null })
        return
      }
      // The text stays as a draft until the save succeeds.
      patch(key, { draft: text })
      if (!d.conflict && !d.missing) void get().save(key, text)
    },

    async reload(key) {
      const api = get().api
      const d = get().docs[key]
      if (!api || !d) return
      try {
        apply(key, await api.readFile(d.projectId, d.path))
      } catch (e) {
        patch(key, { conflict: false, saveError: msgOf(e) })
      }
    },

    async keepMine(key) {
      const api = get().api
      const d = get().docs[key]
      const text = currentText(key)
      if (!api || !d || text === null) return
      try {
        const out = await api.writeNote(d.projectId, d.path, text, null, d.format)
        const now = get().docs[key]
        patch(key, {
          hash: out.hash,
          format: { ...(now ?? d).format, encoding: out.encoding, bom: out.bom },
          base: normalize(text),
          dirty: false,
          conflict: false,
          missing: false,
          saveError: null,
          draft: null,
        })
      } catch (e) {
        patch(key, { saveError: msgOf(e) })
      }
    },

    async recreate(key) {
      await get().keepMine(key)
    },

    async saveAsCopy(key) {
      const api = get().api
      const d = get().docs[key]
      const text = currentText(key)
      if (!api || !d || text === null) return
      try {
        const stem = baseName(d.path).replace(/\.(md|markdown)$/i, '')
        const copy = await api.createNote(d.projectId, dirName(d.path), '', `${stem} (copy)`, text)
        const c = await api.readFile(d.projectId, copy)
        relocate(d.projectId, d.path, copy)
        const k2 = docKey(d.projectId, copy)
        patch(k2, { content: c, hash: c.hash, format: { encoding: c.encoding, bom: c.bom, newline: c.newline }, base: normalize(c.text ?? ''), dirty: false, conflict: false, missing: false, draft: null })
        void get().loadTree(d.projectId)
      } catch (e) {
        patch(key, { saveError: msgOf(e) })
      }
    },

    onFilesChanged(e) {
      const pid = e.projectId
      for (const m of e.moved) relocate(pid, m.from, m.to)
      // Open notes first (a light question to Rust), then the tree (a scan).
      const touched = (p: string) => e.rescan || e.paths.some((x) => x === p || p.startsWith(`${x}/`))
      for (const [key, d] of Object.entries(get().docs)) {
        if (d.projectId !== pid || !d.content || !touched(d.path)) continue
        void checkDisk(key)
      }
      if (get().trees[pid]) void get().loadTree(pid)
    },

    setMode(mode) {
      set({ mode })
    },

    setQuickOpen(open) {
      set({ quickOpen: open })
    },

    async createNote(projectId, templateId, title, body, dir = '') {
      const api = get().api
      if (!api) return null
      try {
        const path = await api.createNote(projectId, dir, templateId, title, body)
        set({ actionError: null })
        void get().loadTree(projectId)
        get().openFile(projectId, path)
        return path
      } catch (e) {
        set({ actionError: msgOf(e) })
        return null
      }
    },

    async rename(projectId, path, newName) {
      const api = get().api
      if (!api) return null
      // First settle the old path: save in flight and pending changes.
      const inside = (p: string) => p === path || p.startsWith(`${path}/`)
      for (const [k, d] of Object.entries(get().docs)) {
        if (d.projectId !== projectId || !inside(d.path)) continue
        await inflight.get(d.uid)
        if (get().docs[k]?.dirty) await get().save(k)
      }
      try {
        const to = await api.renamePath(projectId, path, newName)
        // The renamed folder carries the notes open inside it, and the tabs of notes not loaded yet.
        const moved = new Set<string>()
        for (const d of Object.values(get().docs)) if (d.projectId === projectId && inside(d.path)) moved.add(d.path)
        for (const t of stripOf(projectId).items) if (t.path && inside(t.path)) moved.add(t.path)
        for (const p of moved) relocate(projectId, p, to + p.slice(path.length))
        set({ actionError: null })
        void get().loadTree(projectId)
        return to
      } catch (e) {
        set({ actionError: msgOf(e) })
        return null
      }
    },

    async flushAll() {
      const api = get().api
      if (!api) return
      await Promise.allSettled([...inflight.values()])
      const pending = () => Object.entries(get().docs).filter(([k, d]) => d.content?.note && (d.dirty || d.draft !== null || d.conflict || d.missing) && (() => {
        const t = currentText(k)
        return t !== null && normalize(t) !== d.base
      })())
      for (const [k, d] of pending()) {
        if (!d.conflict && !d.missing) await get().save(k, currentText(k) ?? undefined)
      }
      for (const [k, d] of pending()) {
        const text = currentText(k)
        if (text === null) continue
        const stem = baseName(d.path).replace(/\.(md|markdown)$/i, '')
        for (const dir of [...new Set([dirName(d.path), ''])]) {
          try {
            await api.createNote(d.projectId, dir, '', `${stem} (copy)`, text)
            break
          } catch {
            // Folder vanished or not writable: try the project root.
          }
        }
      }
    },
  }

  /** The file may have changed on disk (watcher event). */
  async function checkDisk(key: string) {
    const api = get().api
    const d = get().docs[key]
    if (!api || !d) return
    // During a save the reference hash is about to change: recheck after.
    if (d.saving) {
      recheck.add(d.uid)
      return
    }
    let obs: DiskObservation
    try {
      const st = await api.fileStatus(d.projectId, d.path)
      obs = !st.exists ? 'missing' : st.hash === get().docs[key]?.hash ? 'unchanged' : 'changed'
    } catch {
      return
    }
    const now = get().docs[key]
    if (!now) return
    if (now.saving) {
      recheck.add(now.uid)
      return
    }
    if (now.conflict) {
      // Open conflict: editor and file stay as they are until the user chooses. If the file goes
      // back to what it was, the conflict is gone.
      if (obs === 'missing') patch(key, { missing: true })
      else if (obs === 'changed') patch(key, { missing: false })
      else {
        patch(key, { missing: false, conflict: false })
        if (unsaved(key)) schedule(key)
      }
      return
    }
    switch (diskReaction(obs, unsaved(key), now.missing)) {
      case 'markMissing':
        patch(key, { missing: true })
        break
      case 'restored':
        patch(key, { missing: false })
        if (unsaved(key)) schedule(key)
        break
      case 'reload':
        try {
          const c = await api.readFile(now.projectId, now.path)
          // The live text is checked now, at the moment it would be replaced.
          if (unsaved(key)) {
            cancelTimer(key)
            patch(key, { conflict: true })
          } else apply(key, c)
        } catch (e) {
          patch(key, { saveError: msgOf(e) })
        }
        break
      case 'conflict':
        cancelTimer(key)
        patch(key, { conflict: true, missing: false })
        break
      case 'none':
        break
    }
  }
})
