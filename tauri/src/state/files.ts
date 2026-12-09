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
import { applyPatch, baseName, dirName } from '../files/tree'
import * as tabs from '../files/tabs'
import * as layouts from '../files/layout'
import { P as PHRASES } from '../ui/labels'
import type { NoteTab, SavedTabs, TabItem, TabStrip } from '../files/tabs'
import type { Edge, Layout, NodePath, SplitDir } from '../files/layout'
import type { SavedLayout, SavedLayoutTab } from '../ipc/types'

export type NoteMode = 'live' | 'source' | 'read'

export const AUTOSAVE_MS = 1000
/** Quick open's recent files per place (T22d: saved in `tauri-state.json`). */
export const RECENTS = 10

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
  /** Its editor closed after the note moved (rename): kept only so the next editor starts from its text. */
  closed?: boolean
}

/**
 * T19a: the same note may be open in two panes. Each editor registers; the note sees one handle per
 * note (stable while at least one editor is open): text from the first editor (they hold the same
 * document, see `NoteEditor`), reloads into all, the edit counter summed.
 */
type EditorGroup = { list: EditorHandle[]; handle: EditorHandle }
const editors = new Map<string, EditorGroup>()
export const docKey = (projectId: string, path: string) => `${projectId}:${path}`
export const editorOf = (key: string): EditorHandle | undefined => editors.get(key)?.handle
/** T19a: every editor open on the note (one per pane that shows it). */
export const editorsOf = (key: string): EditorHandle[] => editors.get(key)?.list ?? []
/** T19b: every open note editor (a font change is measured again in all of them). */
export const allEditors = (): EditorHandle[] => [...editors.values()].flatMap((g) => g.list.filter((h) => !h.closed))

function groupHandle(g: EditorGroup): EditorHandle {
  const first = () => g.list.find((h) => !h.closed) ?? g.list[0]
  return {
    getText: () => first().getText(),
    replace: (t) => g.list.forEach((h) => h.replace(t)),
    seq: () => g.list.reduce((n, h) => n + h.seq(), 0),
    get view() {
      return first()?.view
    },
  }
}

/** T16a: where the reader was in a note (kept when its tab is left, restored when it comes back). */
export type NoteView = { anchor: number; head: number; scrollTop: number }
const views = new Map<string, NoteView>()
export const rememberView = (key: string, v: NoteView) => void views.set(key, v)
export const viewOf = (key: string) => views.get(key)
/** For the tests: no remembered positions. */
export const clearViews = () => views.clear()

/** Attaches the editor; returns the function that detaches it (only if it is still attached). */
export function registerEditor(key: string, h: EditorHandle): () => void {
  let g = editors.get(key)
  if (!g) {
    const group: EditorGroup = { list: [], handle: null as unknown as EditorHandle }
    group.handle = groupHandle(group)
    g = group
    editors.set(key, g)
  }
  // An editor that closed after a move has handed over its text: the new one replaces it.
  g.list = [...g.list.filter((x) => !x.closed), h]
  return () => {
    const cur = editors.get(key)
    if (cur?.list.includes(h)) {
      cur.list = cur.list.filter((x) => x !== h)
      if (!cur.list.length) editors.delete(key)
      return
    }
    // The note moved meanwhile, and the group with it: the next editor at the new path starts from
    // this text (it may hold edits not yet on disk), then replaces it.
    h.closed = true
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
  /** T16a: the Notes pane's tabs, per project. T19a: the active pane's strip (the layout has them all). */
  tabs: Record<string, TabStrip>
  /** T19a: the Knowledge pane's panes and split, per project. */
  layouts: Record<string, Layout>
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
  /** T21a: grows at every breadcrumb request (unique across stores): the tree reveals the folder once
   *  per request, not again each time it mounts. */
  browseSeq: Record<string, number>
  /** Error of the last action (new note, rename). */
  actionError: string | null

  setApi(api: IpcClient): void
  /**
   * T21a: one `scan_files` in flight per area. A caller arriving while one runs awaits it (the column,
   * the pane and the chat opening together cost one scan). `fresh`: the caller knows the disk changed
   * after that scan began (a watcher event, a note it created): it awaits the scan in flight and then
   * one more (at most one waits, whoever asks meanwhile shares it).
   */
  loadTree(projectId: string, fresh?: boolean): Promise<void>
  /**
   * T21b: the area's files changed (a watcher event, a note Cortex created or renamed): asks Rust for
   * what changed since the tree's revision and patches the tree (and the sorted notes list) in place
   * of reloading it. `full` (or a tree without a revision): a reload. One request in flight per area;
   * a call meanwhile asks once more after it.
   */
  syncTree(projectId: string): Promise<void>
  setExpanded(projectId: string, f: (cur: Set<string>) => Set<string>): void
  /** Opens a file in the pane (or next to the chat). In the pane it follows the tab rules. */
  openFile(projectId: string, path: string, beside?: boolean, opts?: { newTab?: boolean }): void
  /** T18a: a read-only knowledge item (memory, chat, Session, MCP server) in the tab strip, by the same
   *  rules as a note. It has no editor and no save path. */
  openItem(projectId: string, item: TabItem, opts?: { newTab?: boolean }): void
  /** ⌘T: an empty tab. */
  newTab(projectId: string): void
  /** T19a: `paneId` (default: the active pane) also becomes the active pane. */
  activateTab(projectId: string, index: number, paneId?: number): void
  /** ⌘1–⌘9 (9 = the last one). */
  nthTab(projectId: string, n: number): void
  cycleTab(projectId: string, dir: 1 | -1): void
  moveTab(projectId: string, from: number, to: number, paneId?: number): void
  setPinned(projectId: string, index: number, pinned: boolean, paneId?: number): void
  /**
   * Closes a tab (the active one if `index` is missing). Pinned: only a hint. Unsaved: saved first;
   * if that is not possible (conflict, vanished file, error) the pane asks. T19a: a pane whose last
   * tab closes closes too (unless it is the only one).
   */
  closeTab(projectId: string, index?: number, paneId?: number): Promise<void>
  /** The answer to the question of `closeTab`. */
  resolveClose(projectId: string, choice: 'save' | 'discard' | 'cancel'): Promise<void>
  /** T16a restore: the saved tabs, without the ones whose file is gone. */
  restoreTabs(projectId: string, saved: SavedTabs, exists: (path: string) => boolean): void
  /** T19a restore: the saved layout, without the tabs whose note or item is gone. */
  restoreLayout(projectId: string, saved: SavedLayout, exists: (t: SavedLayoutTab) => boolean): void
  /** T19a: the pane the shortcuts act on. */
  focusPane(projectId: string, paneId: number): void
  /** ⌘⌥←/→. */
  focusNeighbour(projectId: string, dir: 1 | -1): void
  /**
   * ⌘\ (row) / ⌥⌘\ (column): the active pane (or `paneId`) splits; the new pane shows the same tab
   * (the same note in both, one document), or a new tab. False if the bounds do not allow it (a hint).
   */
  splitPane(projectId: string, dir: SplitDir, paneId?: number): boolean
  /** A tab dragged onto a pane: its tab bar (`index`), its center, or an edge (split there). */
  dropTab(projectId: string, tabId: number, toPane: number, where: { index: number } | Edge | 'center'): void
  /** A divider moved (`ratio`: the first part's share). */
  setRatio(projectId: string, path: NodePath, ratio: number): void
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

/** T21a: breadcrumb requests, counted for the whole session (see `browseSeq`). */
let browseRequests = 0

export const useFiles = create<FilesState>()((set, get) => {
  // Timers, saves in flight and pending requests go by identity (`uid`), not by path: a note that
  // changes path while saving continues on the new path.
  const timers = new Map<number, ReturnType<typeof setTimeout>>()
  const treeSeq: Record<string, number> = {}
  /** The scan in flight per area (with the client it went through: another client never shares it). */
  const treeLoading = new Map<string, { api: IpcClient; run: Promise<void> }>()
  const treeAgain = new Map<string, Promise<void>>()
  const syncing = new Map<string, Promise<void>>()
  const syncAgain = new Set<string>()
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
    return editorOf(key)?.getText() ?? d?.draft ?? null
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
    editorOf(key)?.replace(c.text ?? '')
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
      const there = editors.get(k2)
      if (there) there.list.push(...ed.list)
      else editors.set(k2, ed)
    }
    const view = views.get(k1)
    if (view) {
      views.delete(k1)
      views.set(k2, view)
    }
    const swap = (p: string | null | undefined) => (p === from ? to : (p ?? null))
    const l = get().layouts[projectId]
    if (l) setLayout(projectId, { ...l, panes: l.panes.map((p) => ({ ...p, strip: tabs.renamed(p.strip, from, to) })) })
    else {
      const strip = get().tabs[projectId]
      if (strip) set({ tabs: { ...get().tabs, [projectId]: tabs.renamed(strip, from, to) } })
    }
    set({
      docs,
      open: { ...get().open, [projectId]: swap(get().open[projectId]) },
      side: { ...get().side, [projectId]: swap(get().side[projectId]) },
      recents: { ...get().recents, [projectId]: (get().recents[projectId] ?? []).map((p) => (p === from ? to : p)) },
    })
  }

  /* ---------- T16a: tabs; T19a: panes ---------- */

  let nextTabId = 1
  const newId = () => nextTabId++
  let nextPaneId = 1
  const newPaneId = () => nextPaneId++
  const snapshotIds = (l: Layout | undefined) => new Set(l ? layouts.allTabs(l).flatMap((t) => (tabs.isSnapshotTab(t) && t.item ? [t.item.ref.replace(/^snapshot:/, '')] : [])) : [])
  /** The layout changes: `tabs` mirrors the active pane's strip, `open` its active note. A snapshot no
   *  tab holds any more is deleted (it cannot be reopened from anywhere). */
  const setLayout = (projectId: string, l: Layout) => {
    const before = get().layouts[projectId]
    const strip = layouts.activePane(l).strip
    set({ layouts: { ...get().layouts, [projectId]: l }, tabs: { ...get().tabs, [projectId]: strip }, open: { ...get().open, [projectId]: tabs.activePath(strip) } })
    const api = get().api
    if (!api || !before) return
    const now = snapshotIds(l)
    for (const id of snapshotIds(before)) if (!now.has(id)) void api.knowledgeSnapshotDelete(projectId, id).catch(() => undefined)
  }
  /** The project's layout (one pane holding `tabs` if there is none yet). */
  const layoutOf = (projectId: string): Layout => get().layouts[projectId] ?? layouts.singleLayout(newPaneId(), get().tabs[projectId] ?? tabs.EMPTY_STRIP)
  const paneIdOf = (projectId: string, paneId?: number) => {
    const l = get().layouts[projectId]
    return l && paneId !== undefined && layouts.paneOf(l, paneId) ? paneId : l?.active
  }
  /** A pane's strip changes (default: the active pane). */
  const commit = (projectId: string, strip: TabStrip, paneId?: number) => {
    const l = layoutOf(projectId)
    setLayout(projectId, layouts.withStrip(l, paneIdOf(projectId, paneId) ?? l.active, strip))
  }
  const stripOf = (projectId: string, paneId?: number): TabStrip => {
    const l = get().layouts[projectId]
    if (!l) return get().tabs[projectId] ?? tabs.EMPTY_STRIP
    return (paneId !== undefined ? layouts.paneOf(l, paneId) : undefined)?.strip ?? layouts.activePane(l).strip
  }
  /** Every tab of the project, in every pane. */
  const everyTab = (projectId: string): NoteTab[] => {
    const l = get().layouts[projectId]
    return l ? layouts.allTabs(l) : (get().tabs[projectId]?.items ?? [])
  }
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
   * A note no tab (in any pane) and no side pane shows any more, with nothing unsaved: forgotten
   * (reread next time). Its editor may still be mounted for this render: `unsaved` reads its live
   * text, and its `detach` finds no note and does nothing.
   */
  const release = (projectId: string, path: string | null) => {
    if (!path) return
    if (everyTab(projectId).some((t) => t.path === path) || get().side[projectId] === path) return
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
  /** Removes a tab from its pane; a pane left empty closes (unless it is the only one). */
  const takeOut = (projectId: string, tabId: number) => {
    const l = layoutOf(projectId)
    const pane = layouts.paneWithTab(l, tabId)
    if (!pane) return l
    const strip = tabs.removeTab(pane.strip, tabId)
    return strip.items.length === 0 && l.panes.length > 1 ? layouts.removePane(l, pane.id) : layouts.withStrip(l, pane.id, strip)
  }
  const dropTab = (projectId: string, tab: NoteTab) => {
    setLayout(projectId, takeOut(projectId, tab.id))
    set({ closeAsk: { ...get().closeAsk, [projectId]: null } })
    release(projectId, tab.path)
  }
  /** A copy of a tab for another pane (same note or item, new id). */
  const copyOf = (t: NoteTab): NoteTab => ({ ...t, id: newId(), pinned: false })
  const sameIn = (strip: TabStrip, tab: NoteTab) => strip.items.findIndex((t) => (tab.item ? t.item?.ref === tab.item.ref : !t.item && t.path !== null && t.path === tab.path))
  /** A tab put into a strip at `index` (after the pinned ones); if the strip already holds the same
   *  note or item, that tab is activated instead. The caller checked there is room. */
  const insertInto = (strip: TabStrip, tab: NoteTab, index: number): TabStrip => {
    const same = sameIn(strip, tab)
    if (same >= 0) return { ...strip, active: same }
    const items = [...strip.items]
    const pinned = items.filter((t) => t.pinned).length
    const at = Math.min(Math.max(index, tab.pinned ? 0 : pinned), tab.pinned ? pinned : items.length)
    items.splice(at, 0, tab)
    return { items, active: at }
  }

  return {
    api: null,
    trees: {},
    treeErrors: {},
    expanded: {},
    recents: {},
    open: {},
    tabs: {},
    layouts: {},
    closeAsk: {},
    tabHint: {},
    side: {},
    sideWidth: 0.45,
    docs: {},
    mode: 'live',
    quickOpen: false,
    browseDir: {},
    browseSeq: {},
    actionError: null,

    setApi(api) {
      if (get().api !== api) set({ api })
    },

    loadTree(projectId, fresh = false) {
      const api = get().api
      if (!api) return Promise.resolve()
      const running = treeLoading.get(projectId)?.api === api ? treeLoading.get(projectId)!.run : undefined
      if (running) {
        if (!fresh) return running
        let next = treeAgain.get(projectId)
        if (!next) {
          next = running.then(() => {
            treeAgain.delete(projectId)
            return get().loadTree(projectId)
          })
          treeAgain.set(projectId, next)
        }
        return next
      }
      const seq = (treeSeq[projectId] = (treeSeq[projectId] ?? 0) + 1)
      const entry: { api: IpcClient; run: Promise<void> } = { api, run: Promise.resolve() }
      entry.run = (async () => {
        try {
          const t = await api.scanFiles(projectId)
          if (treeSeq[projectId] !== seq) return
          set({ trees: { ...get().trees, [projectId]: t }, treeErrors: { ...get().treeErrors, [projectId]: null } })
        } catch (e) {
          if (treeSeq[projectId] === seq) set({ treeErrors: { ...get().treeErrors, [projectId]: msgOf(e) } })
        } finally {
          if (treeLoading.get(projectId) === entry) treeLoading.delete(projectId)
        }
      })()
      treeLoading.set(projectId, entry)
      return entry.run
    },

    syncTree(projectId) {
      const api = get().api
      const first = get().trees[projectId]
      if (!api || !first) return Promise.resolve()
      if (first.revision === undefined) return get().loadTree(projectId, true)
      const running = syncing.get(projectId)
      if (running) {
        syncAgain.add(projectId)
        return running
      }
      const run = (async () => {
        try {
          // A few rounds at most: each one asks for what changed after the tree it found.
          for (let round = 0; round < 8; round++) {
            syncAgain.delete(projectId)
            const cur = get().trees[projectId]
            if (!cur) return
            if (cur.revision === undefined) {
              await get().loadTree(projectId, true)
              return
            }
            const p = await api.filesChanges(projectId, cur.revision)
            const now = get().trees[projectId]
            if (now !== cur) {
              // Reloaded (or patched) meanwhile: ask again from there.
              syncAgain.add(projectId)
            } else if (p.full) {
              await get().loadTree(projectId, true)
            } else if (p.revision !== cur.revision) {
              const changed = p.removed.length || p.folders.length || p.entries.length
              set({
                trees: {
                  ...get().trees,
                  [projectId]: {
                    ...cur,
                    nodes: changed ? applyPatch(cur.nodes, p) : cur.nodes,
                    files: p.files,
                    notes: p.notes,
                    truncated: p.truncated,
                    notesTruncated: p.notesTruncated,
                    revision: p.revision,
                  },
                },
              })
            }
            if (!syncAgain.has(projectId)) return
          }
        } catch {
          // The tree stays as it is; the next change asks again.
        } finally {
          syncing.delete(projectId)
        }
      })()
      syncing.set(projectId, run)
      return run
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

    activateTab(projectId, index, paneId) {
      const pane = paneIdOf(projectId, paneId)
      if (pane !== undefined && paneId !== undefined) get().focusPane(projectId, pane)
      const strip = stripOf(projectId, pane)
      if (!strip.items[index] || index === strip.active) return
      flushLeaving(projectId, tabs.activePath(strip))
      commit(projectId, { ...strip, active: index }, pane)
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

    moveTab(projectId, from, to, paneId) {
      const pane = paneIdOf(projectId, paneId)
      commit(projectId, tabs.moveTab(stripOf(projectId, pane), from, to), pane)
    },

    setPinned(projectId, index, pinned, paneId) {
      const pane = paneIdOf(projectId, paneId)
      commit(projectId, tabs.setPinned(stripOf(projectId, pane), index, pinned), pane)
    },

    async closeTab(projectId, index, paneId) {
      const strip = stripOf(projectId, paneIdOf(projectId, paneId))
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
      const still = everyTab(projectId).find((t) => t.id === tab.id)
      if (still) dropTab(projectId, still)
    },

    async resolveClose(projectId, choice) {
      const id = get().closeAsk[projectId]
      const tab = everyTab(projectId).find((t) => t.id === id)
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
        // The editor that is closing must not save the discarded text. Shown elsewhere too (beside
        // the chat, another pane): back to the disk's text there.
        const d = get().docs[k]
        const elsewhere = get().side[projectId] === tab.path || everyTab(projectId).some((t) => t.id !== tab.id && t.path === tab.path)
        if (d && !elsewhere) {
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

    restoreLayout(projectId, saved, exists) {
      const restored = layouts.fromSavedLayout(saved, exists, newId, newPaneId)
      if (!restored) {
        if (!get().layouts[projectId]) set({ tabs: { ...get().tabs, [projectId]: tabs.EMPTY_STRIP }, open: { ...get().open, [projectId]: null } })
        return
      }
      // Tabs opened meanwhile (before the checks came back) join the restored active pane; the one
      // the user is on stays active.
      const mine = get().layouts[projectId] ? layouts.activePane(get().layouts[projectId]).strip : get().tabs[projectId]
      let l = restored
      if (mine?.items.length) {
        const target = layouts.activePane(restored)
        l = layouts.withStrip(restored, target.id, tabs.merged(target.strip, mine))
      }
      setLayout(projectId, l)
      for (const t of layouts.allTabs(l)) if (t.path) addRecent(projectId, t.path)
      for (const p of l.panes) {
        const path = tabs.activePath(p.strip)
        if (path && !get().docs[docKey(projectId, path)]) void get().loadDoc(projectId, path)
      }
    },

    focusPane(projectId, paneId) {
      const l = get().layouts[projectId]
      if (!l || l.active === paneId || !layouts.paneOf(l, paneId)) return
      setLayout(projectId, layouts.focused(l, paneId))
    },

    focusNeighbour(projectId, dir) {
      const l = get().layouts[projectId]
      const to = l && layouts.neighbour(l, dir)
      if (to !== null && to !== undefined) get().focusPane(projectId, to)
    },

    splitPane(projectId, dir, paneId) {
      const l = layoutOf(projectId)
      const from = paneIdOf(projectId, paneId) ?? l.active
      if (!layouts.canSplit(l, from, dir)) {
        hint(projectId, PHRASES.tooManyPanes)
        return false
      }
      const cur = tabs.activeTab(layouts.paneOf(l, from)?.strip)
      const tab: NoteTab = cur && !tabs.isEmptyTab(cur) ? copyOf(cur) : { id: newId(), path: null, pinned: false }
      const next = layouts.splitPane(l, from, dir, { id: newPaneId(), strip: { items: [tab], active: 0 } })
      if (!next) return false
      setLayout(projectId, next)
      return true
    },

    dropTab(projectId, tabId, toPane, where) {
      const l0 = layoutOf(projectId)
      const source = layouts.paneWithTab(l0, tabId)
      const target = layouts.paneOf(l0, toPane)
      const tab = source?.strip.items.find((t) => t.id === tabId)
      if (!source || !target || !tab) return
      if (typeof where === 'object') {
        // Onto a tab bar: within the same pane it is a reorder.
        if (source.id === target.id) {
          const from = source.strip.items.indexOf(tab)
          commit(projectId, tabs.moveTab(source.strip, from, where.index), source.id)
          return
        }
        if (target.strip.items.length >= tabs.MAX_TABS && sameIn(target.strip, tab) < 0) return hint(projectId, PHRASES.tooManyTabs)
        const l = takeOut(projectId, tabId)
        const into = layouts.paneOf(l, target.id)
        if (!into) return
        setLayout(projectId, layouts.focused(layouts.withStrip(l, into.id, insertInto(into.strip, tab, where.index)), into.id))
        return
      }
      if (where === 'center') {
        if (source.id === target.id) return get().focusPane(projectId, target.id)
        if (target.strip.items.length >= tabs.MAX_TABS && sameIn(target.strip, tab) < 0) return hint(projectId, PHRASES.tooManyTabs)
        const l = takeOut(projectId, tabId)
        const into = layouts.paneOf(l, target.id)
        if (!into) return
        setLayout(projectId, layouts.focused(layouts.withStrip(l, into.id, insertInto(into.strip, tab, into.strip.items.length)), into.id))
        return
      }
      // An edge: the tab moves into a new pane there. A pane's only tab cannot split its own pane.
      if (source.id === target.id && source.strip.items.length === 1) return
      const { dir, before } = layouts.edgeSplit(where)
      // Taken out first: a pane it leaves empty closes and makes room.
      const l = takeOut(projectId, tabId)
      const next = layouts.splitPane(l, target.id, dir, { id: newPaneId(), strip: { items: [{ ...tab, pinned: false }], active: 0 } }, before)
      if (!next) {
        hint(projectId, PHRASES.tooManyPanes)
        return
      }
      setLayout(projectId, next)
    },

    setRatio(projectId, path, ratio) {
      const l = get().layouts[projectId]
      if (l) setLayout(projectId, layouts.setRatio(l, path, ratio))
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
      set({ browseDir: { ...get().browseDir, [projectId]: dir }, browseSeq: { ...get().browseSeq, [projectId]: ++browseRequests } })
      if (!cur) return
      // A pinned tab never changes note; one with unsaved changes keeps them in view.
      if (cur.pinned || tabs.isSnapshotTab(cur) || (cur.path && holds(projectId, cur.path))) commit(projectId, tabs.addEmpty(strip, newId()))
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
      const edStart = editorOf(key)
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
          const ed = editorOf(k)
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
          // Rust drops the watcher's echo of our own save: ask for the patch (one entry) here.
          if (out.status === 'saved' && get().trees[now.projectId]) void get().syncTree(now.projectId)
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
        if (out.status === 'saved' && get().trees[d.projectId]) void get().syncTree(d.projectId)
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
        void get().syncTree(d.projectId)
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
      // T21b: a patch of what changed, not the whole tree again.
      if (get().trees[pid]) void get().syncTree(pid)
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
        void get().syncTree(projectId)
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
        for (const t of everyTab(projectId)) if (t.path && inside(t.path)) moved.add(t.path)
        for (const p of moved) relocate(projectId, p, to + p.slice(path.length))
        set({ actionError: null })
        void get().syncTree(projectId)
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
