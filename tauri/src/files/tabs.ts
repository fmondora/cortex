// T16a: Obsidian-style tabs in the Notes pane, the pure part (rules, shortcuts, persisted shape).
// The store (`state/files.ts`) owns the strips; nothing here touches the disk or the DOM.
//
// Rules:
// - one tab per note: opening a note that is already open activates its tab;
// - otherwise the note goes into the active tab if it is not pinned and has no unsaved changes,
//   else into a new tab right after the active one;
// - pinned tabs sit first, keep their order among themselves and are never replaced;
// - a tab without a path is a «New tab» (the note list and the quick open prompt), unless it holds a
//   read-only knowledge item (T18a: a bot memory, a chat, a Session, an MCP server), which has no path.
//   Item tabs follow the same rules (one tab per item, replaced like a clean note). T19a: a snapshot tab
//   (an MCP result, an Ask answer) is never replaced (it cannot be reopened from a list), and every
//   typed tab is saved in the split layout (`files/layout.ts`); the T16a `tabs` key keeps the notes.

import { baseName } from './tree'
import { modKey, otherModKey } from '../ui/platform'

export const MAX_TABS = 30

/** T18a: what a tab holds. `note` and `file` have a path; the others are read-only knowledge items.
 *  T19a: `mcpResult` and `askAnswer` are read-only snapshots (`snapshot:<id>`). */
export type TabKind = 'note' | 'file' | 'memory' | 'chat' | 'session' | 'mcp' | 'ask' | 'mcpResult' | 'askAnswer' | 'attachment'
export type ItemKind = Exclude<TabKind, 'note' | 'file'>
export const ITEM_KINDS: ItemKind[] = ['memory', 'chat', 'session', 'mcp', 'ask', 'mcpResult', 'askAnswer', 'attachment']
/** A read-only item in a tab: `ref` is its stable reference (Rust's for memories, chats and Sessions;
 *  `mcp:<server id>` for an MCP server; T18d: `ask:<area id>` for the area's Ask tab; T19a:
 *  `snapshot:<UUID>` for a snapshot; T22f: `attachment:<path relative to the data folder>` for a chat
 *  attachment opened read-only). */
export type TabItem = { kind: ItemKind; ref: string; title: string }
export type NoteTab = { id: number; path: string | null; pinned: boolean; item?: TabItem | null }

const NOTE_RE = /\.(md|markdown)$/i
/** The tab's kind (an empty tab has none). */
export function tabKind(t: Pick<NoteTab, 'path' | 'item'> | null | undefined): TabKind | null {
  if (!t) return null
  if (t.item) return t.item.kind
  if (t.path === null) return null
  return NOTE_RE.test(t.path) ? 'note' : 'file'
}
/** A «New tab»: no note, no item. */
export const isEmptyTab = (t: NoteTab) => t.path === null && !t.item
/** T19a: a snapshot (MCP result, Ask answer): never replaced by another item. */
export const isSnapshotTab = (t: Pick<NoteTab, 'item'> | null | undefined) => t?.item?.kind === 'mcpResult' || t?.item?.kind === 'askAnswer'
/** Can be replaced in place by another note or item: not pinned, nothing unsaved, not a snapshot. */
const replaceable = (t: NoteTab, unsaved: (path: string) => boolean) => !t.pinned && !isSnapshotTab(t) && (t.path === null || !unsaved(t.path))
export type TabStrip = { items: NoteTab[]; active: number }
/** What `tauri-state.json` keeps (`tabs` per project): no empty tabs, no ids. */
export type SavedTabs = { items: { path: string; pinned: boolean }[]; active: number }

export const EMPTY_STRIP: TabStrip = { items: [], active: 0 }

export const activeTab = (s: TabStrip | undefined): NoteTab | null => s?.items[s.active] ?? null
export const activePath = (s: TabStrip | undefined): string | null => activeTab(s)?.path ?? null
export const activeItem = (s: TabStrip | undefined): TabItem | null => activeTab(s)?.item ?? null

/** Pinned first (stable), and the active tab stays the same tab. */
export function normalized(s: TabStrip): TabStrip {
  const current = s.items[s.active]?.id
  const items = [...s.items.filter((t) => t.pinned), ...s.items.filter((t) => !t.pinned)]
  const i = items.findIndex((t) => t.id === current)
  return { items, active: i >= 0 ? i : Math.min(Math.max(s.active, 0), Math.max(items.length - 1, 0)) }
}

export type PlaceOptions = {
  /** Always a new tab (⌘-click, «Open in Notes» from beside the chat). */
  newTab?: boolean
  /** True if the note in that tab has unsaved changes (dirty, draft, conflict). */
  unsaved(path: string): boolean
  nextId(): number
}

/** Where `path` goes: its tab, the active tab, or a new one after the active. */
export function placePath(s: TabStrip, path: string, o: PlaceOptions): TabStrip {
  return place(s, (t) => !t.item && t.path === path, { path }, o)
}

/** T18a: where a read-only item goes, by the same rules (one tab per item). */
export function placeItem(s: TabStrip, item: TabItem, o: PlaceOptions): TabStrip {
  return place(s, (t) => t.item?.ref === item.ref, { path: null, item }, o)
}

/** The tab with `content` instead of what it held (a note tab carries no `item` key). */
function filled(t: Pick<NoteTab, 'id' | 'pinned'>, content: Pick<NoteTab, 'path' | 'item'>): NoteTab {
  return content.item ? { id: t.id, path: null, pinned: t.pinned, item: content.item } : { id: t.id, path: content.path, pinned: t.pinned }
}

function place(s: TabStrip, mine: (t: NoteTab) => boolean, content: Pick<NoteTab, 'path' | 'item'>, o: PlaceOptions): TabStrip {
  const at = s.items.findIndex(mine)
  if (at >= 0) return { ...s, active: at }
  const cur = s.items[s.active]
  if (!o.newTab && cur && replaceable(cur, o.unsaved)) {
    const items = s.items.map((t, i) => (i === s.active ? filled(t, content) : t))
    return { items, active: s.active }
  }
  let items = [...s.items]
  let after = cur ? s.active + 1 : items.length
  if (items.length >= MAX_TABS) {
    // At the limit: the oldest clean unpinned tab that is not the active one makes room.
    const drop = items.findIndex((t, i) => i !== s.active && replaceable(t, o.unsaved))
    // Nothing can go (all pinned or unsaved): no new tab; the caller tells the user.
    if (drop < 0) return s
    items.splice(drop, 1)
    if (drop < after) after--
  }
  const firstUnpinned = items.findIndex((t) => !t.pinned)
  after = Math.max(after, firstUnpinned < 0 ? items.length : firstUnpinned)
  items.splice(after, 0, filled({ id: o.nextId(), pinned: false }, content))
  return { items, active: after }
}

/** ⌘T: an empty tab after the active one (after the pinned ones). */
export function addEmpty(s: TabStrip, id: number): TabStrip {
  if (s.items.length >= MAX_TABS) {
    const empty = s.items.findIndex(isEmptyTab)
    return empty >= 0 ? { ...s, active: empty } : s
  }
  const firstUnpinned = s.items.findIndex((t) => !t.pinned)
  const after = Math.max(s.items.length ? s.active + 1 : 0, firstUnpinned < 0 ? s.items.length : firstUnpinned)
  const items = [...s.items]
  items.splice(after, 0, { id, path: null, pinned: false })
  return { items, active: after }
}

/** Removes the tab: the one to its right becomes active (else the one to its left). */
export function removeTab(s: TabStrip, id: number): TabStrip {
  const at = s.items.findIndex((t) => t.id === id)
  if (at < 0) return s
  const items = s.items.filter((t) => t.id !== id)
  if (at !== s.active) {
    const keep = s.items[s.active]?.id
    return { items, active: Math.max(0, items.findIndex((t) => t.id === keep)) }
  }
  return { items, active: Math.min(at, Math.max(items.length - 1, 0)) }
}

/** Drag: `from` lands at `to`, without crossing the pinned/unpinned border. */
export function moveTab(s: TabStrip, from: number, to: number): TabStrip {
  const t = s.items[from]
  if (!t || from === to) return s
  const pinned = s.items.filter((x) => x.pinned).length
  const [lo, hi] = t.pinned ? [0, pinned - 1] : [pinned, s.items.length - 1]
  const dest = Math.min(Math.max(to, lo), hi)
  if (dest === from) return s
  const keep = s.items[s.active]?.id
  const items = [...s.items]
  items.splice(from, 1)
  items.splice(dest, 0, t)
  return { items, active: Math.max(0, items.findIndex((x) => x.id === keep)) }
}

/** Pin goes to the end of the pinned group, unpin to the start of the unpinned one. */
export function setPinned(s: TabStrip, index: number, pinned: boolean): TabStrip {
  const t = s.items[index]
  if (!t || t.pinned === pinned) return s
  const keep = s.items[s.active]?.id
  const rest = s.items.filter((_, i) => i !== index)
  const border = rest.filter((x) => x.pinned).length
  rest.splice(border, 0, { ...t, pinned })
  return { items: rest, active: Math.max(0, rest.findIndex((x) => x.id === keep)) }
}

/** ⌃Tab / ⌃⇧Tab, wrapping around. */
export const cycled = (s: TabStrip, dir: 1 | -1): TabStrip =>
  s.items.length < 2 ? s : { ...s, active: (s.active + dir + s.items.length) % s.items.length }

/** ⌘1–⌘8: tab n; ⌘9: the last one. */
export function nth(s: TabStrip, n: number): TabStrip {
  if (!s.items.length) return s
  const i = n >= 9 ? s.items.length - 1 : n - 1
  return i < s.items.length ? { ...s, active: i } : s
}

/** The note moved (rename, external `mv`): same tab, new path. If `to` already had a tab, the two
 *  become one (pinned if either was; active if either was). */
export function renamed(s: TabStrip, from: string, to: string): TabStrip {
  const moved = s.items.find((t) => t.path === from)
  if (!moved) return s
  const other = s.items.find((t) => t.path === to && t.id !== moved.id)
  const activeId = s.items[s.active]?.id
  const items = s.items.filter((t) => t !== other).map((t) => (t === moved ? { ...t, path: to, pinned: t.pinned || !!other?.pinned } : t))
  const want = activeId === other?.id ? moved.id : activeId
  return normalized({ items, active: Math.max(0, items.findIndex((t) => t.id === want)) })
}

/** For `tauri-state.json`: the tabs with a note, the active one by position among them (T18a: item
 *  tabs, without a path, are not saved). */
export function toSaved(s: TabStrip | undefined): SavedTabs | null {
  if (!s) return null
  const items: SavedTabs['items'] = []
  let active = 0
  s.items.forEach((t, i) => {
    if (t.path === null) {
      if (i === s.active) active = Math.max(0, items.length - 1)
      return
    }
    if (i === s.active) active = items.length
    items.push({ path: t.path, pinned: t.pinned })
  })
  return items.length ? { items: items.slice(0, MAX_TABS), active: Math.min(active, MAX_TABS - 1) } : null
}

/** From the saved shape (already checked by Rust); `exists` drops tabs whose file is gone. */
export function fromSaved(saved: SavedTabs, exists: (path: string) => boolean, nextId: () => number): TabStrip | null {
  const want = saved.items[saved.active]?.path
  const seen = new Set<string>()
  const items: NoteTab[] = []
  for (const it of saved.items) {
    if (seen.has(it.path) || !exists(it.path)) continue
    seen.add(it.path)
    items.push({ id: nextId(), path: it.path, pinned: !!it.pinned })
    if (items.length >= MAX_TABS) break
  }
  if (!items.length) return null
  const at = items.findIndex((t) => t.path === want)
  return normalized({ items, active: at >= 0 ? at : Math.min(saved.active, items.length - 1) })
}

/** The restored tabs, then those of `mine` not among them (at most 30); `mine`'s active tab stays active. */
export function merged(restored: TabStrip, mine: TabStrip): TabStrip {
  const have = new Set(restored.items.map((t) => t.path))
  const extra = mine.items.filter((t) => t.path === null || !have.has(t.path))
  const items = [...restored.items, ...extra].slice(0, MAX_TABS)
  const want = mine.items[mine.active]
  let active = items.findIndex((t) => t.id === want?.id)
  if (active < 0 && want?.path) active = items.findIndex((t) => t.path === want.path)
  return normalized({ items, active: active >= 0 ? active : restored.active })
}

/** T16a: the file name without extension (T16b shows the note title). */
export const tabTitle = (path: string | null, newTab: string) => (path === null ? newTab : baseName(path).replace(/\.(md|markdown)$/i, '') || baseName(path))
/** T18a: a tab's title, items included. */
export const tabLabel = (t: Pick<NoteTab, 'path' | 'item'>, newTab: string) => t.item?.title ?? tabTitle(t.path, newTab)

/* ---------- Shortcuts (active only while the Notes pane is visible) ---------- */

export type TabAction = { kind: 'new' } | { kind: 'close' } | { kind: 'nth'; n: number } | { kind: 'cycle'; dir: 1 | -1 }
/** T19a: ⌘\ splits right, ⌥⌘\ splits down, ⌘⌥← / ⌘⌥→ move the focus between panes. */
export type PaneAction = { kind: 'split'; dir: 'row' | 'column' } | { kind: 'focus'; dir: 1 | -1 }
type KeyLike = { key: string; code?: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean; shiftKey: boolean }

/**
 * ⌘T, ⌘1–⌘9, ⌃Tab, ⌃⇧Tab. ⌘W is not read here: the app menu owns it (File › Close Tab), so that it
 * never closes the window while the Notes pane is visible, and is not handled twice.
 */
export function tabShortcut(e: KeyLike): TabAction | null {
  // Ctrl+Tab is Ctrl on every system (⌃Tab on macOS).
  if (e.ctrlKey && !e.metaKey && !e.altKey && e.key === 'Tab') return { kind: 'cycle', dir: e.shiftKey ? -1 : 1 }
  if (!modKey(e) || otherModKey(e) || e.altKey || e.shiftKey) return null
  const k = e.key.toLowerCase()
  if (k === 't') return { kind: 'new' }
  const digit = /^Digit([1-9])$/.exec(e.code ?? '')?.[1] ?? (/^[1-9]$/.test(e.key) ? e.key : null)
  if (digit) return { kind: 'nth', n: Number(digit) }
  return null
}

/** ⌘\, ⌥⌘\, ⌘⌥←, ⌘⌥→ (by key code: with ⌥ the key gives another character). */
export function paneShortcut(e: KeyLike): PaneAction | null {
  if (!modKey(e) || otherModKey(e) || e.shiftKey) return null
  if (e.code === 'Backslash' || e.key === '\\') return { kind: 'split', dir: e.altKey ? 'column' : 'row' }
  if (e.altKey && e.key === 'ArrowLeft') return { kind: 'focus', dir: -1 }
  if (e.altKey && e.key === 'ArrowRight') return { kind: 'focus', dir: 1 }
  return null
}
