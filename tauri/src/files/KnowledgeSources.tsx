// T18a: the Knowledge section's source groups, in the pane's left column (or in sidebar 2 when its
// Knowledge tab is open): Notes & files, MCP servers, Bot memories, Session & chat history. Each group
// folds and shows its count. Notes open in the tab strip as before; the other items open there
// read-only. A bot's own place shows its folder and its memories. T18b: the MCP group lists the
// registry (servers added in Cortex plus those in the area's files) and has «Add MCP». T18c: a search
// field on top opens the knowledge search (⇧⌘F). T23a: an area's «Pinned» group on top (hidden when
// empty; drag or ⌥↑/⌥↓ to reorder), and Pin to Knowledge in the rows' context menu.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Bot, ChevronRight, FolderTree, GitBranch, History, MessageSquare, NotebookText, Plug, Plus, ScrollText, Sparkles, X } from 'lucide-react'
import type { McpEntry, Project, TreeNode } from '../ipc/types'
import { AddMcpSheet } from '../mcp/AddMcpSheet'
import { mcpItem, useMcpState } from '../mcp/entry'
import { useAgentic } from '../state/agentic'
import { useApp } from '../state/store'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useMcp } from '../state/mcp'
import { AREA_GROUPS, BOT_GROUPS, useKnowledge, type SourceGroup } from '../state/knowledge'
import { usePins } from '../state/pins'
import { useWork } from '../state/work'
import { chatTitle, L, P, T } from '../ui/labels'
import { FileIcon, FileTree } from './FileTree'
import { NewNoteMenu, openInPane, openItemInPane, openQuickOpen, preloadEditor } from './FilesPane'
import { SearchField } from './KnowledgeSearch'
import { useNoteMenu } from './PinMenu'
import { baseName, collectNotes, collectOthers, nodeAt } from './tree'
import { isEmptyTab, type TabItem } from './tabs'
import { useWindow } from './windowed'
import { modKey, shortcutText } from '../ui/platform'

/** Rows shown in the history list before «N more». T21a: the notes list has no cap (it is windowed). */
export const LIST_LIMIT = 200

const GROUP_LABEL: Record<SourceGroup, string> = { notes: L.notesAndFiles, mcp: L.mcpServers, memories: L.botMemories, history: L.history, pinned: L.pinned }

const row = 'flex w-full min-w-0 items-center gap-2 rounded-lg px-2 py-1 text-left text-[13px] hover:bg-hover'

function Group({ place, id, count, children, extra }: { place: string; id: SourceGroup; count: number | null; children: ReactNode; extra?: ReactNode }) {
  const open = useKnowledge((s) => !(s.collapsed[place] ?? []).includes(id))
  return (
    <section data-testid="source-group" data-group={id} aria-label={GROUP_LABEL[id]} className="mb-3">
      <div className="flex items-center gap-1">
        <button type="button" aria-expanded={open} onClick={() => useKnowledge.getState().toggle(place, id)} className="flex min-w-0 flex-1 items-center gap-1.5 rounded-lg px-1.5 py-1 text-left text-[12.5px] font-medium text-muted hover:bg-hover hover:text-fg">
          <ChevronRight className={`size-3.5 shrink-0 transition-transform duration-150 ${open ? 'rotate-90' : ''}`} aria-hidden />
          <span className="min-w-0 flex-1 truncate" data-nav title={GROUP_LABEL[id]}>
            {GROUP_LABEL[id]}
          </span>
          <span className="shrink-0 tabular-nums" data-testid="group-count">
            {count ?? '…'}
          </span>
        </button>
        {extra}
      </div>
      {open && <div className="mt-1">{children}</div>}
    </section>
  )
}

/** The active tab's item ref (to mark it in the lists). */
function useActiveRef(place: string) {
  return useFiles((s) => {
    const strip = s.tabs[place]
    return strip?.items[strip.active]?.item?.ref ?? null
  })
}

function ItemRow({ place, item, icon, sub, active }: { place: string; item: TabItem; icon: ReactNode; sub?: string; active: boolean }) {
  return (
    <button
      type="button"
      data-testid="knowledge-item"
      data-ref={item.ref}
      aria-current={active ? 'true' : undefined}
      title={`${item.title} · ${L.readOnly}`}
      onClick={(e) => openItemInPane(place, item, modKey(e))}
      className={`${row} ${active ? 'bg-active' : ''}`}
    >
      {icon}
      <span className="min-w-0 flex-1 truncate">{item.title}</span>
      {sub && <span className="shrink-0 text-[11.5px] text-muted">{sub}</span>}
    </button>
  )
}

/* ---------- Notes & files ---------- */

/** T21a: the notes list's fixed row height (the rows are windowed). */
export const NOTE_ROW_PX = 28

type ListRow = { kind: 'note' | 'file'; node: TreeNode } | { kind: 'header' }

/** T21b: the list's rows without building them (an agent writing into the area updates the tree a few
 *  times a second): every note, then a header, then the other files. */
type Rows = { length: number; at(i: number): ListRow; selectable: number; header: number; nth(k: number): number; indexOf(path: string | null): number | undefined }
const HEADER: ListRow = { kind: 'header' }

function listRows(nodes: TreeNode[]): Rows {
  const notes = collectNotes(nodes)
  const others = collectOthers(nodes)
  const n = notes.length
  return {
    length: n + (others.length ? 1 + others.length : 0),
    at: (i) => (i < n ? { kind: 'note', node: notes[i] } : i === n ? HEADER : { kind: 'file', node: others[i - n - 1] }),
    selectable: n + others.length,
    header: others.length ? n : -1,
    nth: (k) => (k < n ? k : k + 1),
    indexOf(path) {
      const node = path === null ? undefined : nodeAt(nodes, path)
      if (!node || node.dir) return undefined
      const i = notes.indexOf(node)
      if (i >= 0) return i
      const j = others.indexOf(node)
      return j >= 0 ? n + 1 + j : undefined
    },
  }
}

/** T21a: every note, then the other files, windowed: all of them are reachable, only the visible ones
 *  are in the DOM. One tab stop; ↑↓ Home End move between the rows. */
function NotesList({ project }: { project: Project }) {
  const pid = project.id
  const tree = useFiles((s) => s.trees[pid])
  const error = useFiles((s) => s.treeErrors[pid] ?? null)
  const current = useFiles((s) => s.open[pid] ?? null)
  const [focus, setFocus] = useState<string | null>(null)
  const refs = useRef(new Map<string, HTMLButtonElement>())
  const pending = useRef<string | null>(null)
  const noteMenu = useNoteMenu(pid)
  useEffect(() => {
    if (!tree) void useFiles.getState().loadTree(pid)
  }, [pid, tree])
  const rows = useMemo(() => listRows(tree?.nodes ?? []), [tree])
  const win = useWindow(rows.length, NOTE_ROW_PX)
  // The tab stop: the row last focused, else the open note, else the first.
  const firstRow = rows.selectable ? rows.at(rows.nth(0)) : undefined
  const first = firstRow && firstRow.kind !== 'header' ? firstRow.node.path : null
  const stop = focus !== null && rows.indexOf(focus) !== undefined ? focus : current !== null && rows.indexOf(current) !== undefined ? current : first
  // The header (if any) is not a list item: the rows after it are one place earlier.
  const headerAt = rows.header
  // T22d: the open note is scrolled into view once, when the list first has it (a restored place
  // reopens with its note visible in the list).
  const shownOnce = useRef(false)
  useLayoutEffect(() => {
    if (shownOnce.current || current === null) return
    const i = rows.indexOf(current)
    if (i === undefined) return
    shownOnce.current = true
    win.reveal(i)
  })
  useLayoutEffect(() => {
    const key = pending.current
    const el = key ? refs.current.get(key) : undefined
    if (!key || !el) return
    pending.current = null
    const i = rows.indexOf(key)
    if (i !== undefined) win.reveal(i)
    el.focus({ preventScroll: true })
  })
  if (error) return <p className="px-2 text-[12.5px] text-muted">{error}</p>
  if (!tree) return <p className="px-2 text-[12.5px] text-muted" aria-busy="true">{L.loading}</p>
  const focusAt = (i: number | undefined) => {
    const r = i === undefined ? undefined : rows.at(i)
    if (!r || r.kind === 'header') return
    setFocus(r.node.path)
    win.reveal(i!)
    const el = refs.current.get(r.node.path)
    if (el) el.focus({ preventScroll: true })
    else pending.current = r.node.path
  }
  const onKey = (e: KeyboardEvent) => {
    const i = rows.indexOf(stop)
    const at = i === undefined ? -1 : headerAt >= 0 && i > headerAt ? i - 1 : i
    const to = e.key === 'ArrowDown' ? at + 1 : e.key === 'ArrowUp' ? at - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? rows.selectable - 1 : null
    if (to === null || !rows.selectable) return
    e.preventDefault()
    focusAt(rows.nth(Math.max(0, Math.min(rows.selectable - 1, to))))
  }
  const render = (i: number) => {
    const r = rows.at(i)
    const top = i * NOTE_ROW_PX
    if (r.kind === 'header')
      return (
        <p key="header" style={{ top }} className="absolute inset-x-0 flex h-7 items-end px-2 pb-0.5 text-[11.5px] tracking-wide text-muted uppercase">
          {L.otherFiles}
        </p>
      )
    const n = r.node
    return (
      <button
        key={n.path}
        ref={(el) => {
          if (el) refs.current.set(n.path, el)
          else refs.current.delete(n.path)
        }}
        type="button"
        role="listitem"
        data-testid="knowledge-note"
        data-path={n.path}
        aria-current={n.path === current ? 'true' : undefined}
        aria-setsize={rows.selectable}
        aria-posinset={headerAt >= 0 && i > headerAt ? i : i + 1}
        tabIndex={n.path === stop ? 0 : -1}
        title={n.path}
        onFocus={() => setFocus(n.path)}
        onClick={(e) => openInPane(pid, n.path, modKey(e))}
        onContextMenu={(e) => noteMenu.open(e, n.path)}
        style={{ top }}
        className={`${row} absolute inset-x-0 h-7 ${n.path === current ? 'bg-active' : ''}`}
      >
        <FileIcon node={n} className="size-3.5" />
        <span className="min-w-0 flex-1 truncate">{r.kind === 'note' ? (n.title ?? n.name) : n.path}</span>
      </button>
    )
  }
  const out: ReactNode[] = []
  for (let i = win.start; i < win.end; i++) out.push(render(i))
  const si = rows.indexOf(stop)
  if (si !== undefined && (si < win.start || si >= win.end)) out.push(render(si))
  return (
    <>
      <div ref={win.ref} role="list" aria-label={L.notesAndFiles} onKeyDown={onKey} className="relative" style={{ height: win.total }}>
        {out}
      </div>
      {noteMenu.menu}
    </>
  )
}

function NotesLayout() {
  const view = useApp((s) => s.settings.notesView)
  const update = useApp((s) => s.updateSettings)
  const opt = (value: 'knowledge' | 'folders', label: string, icon: ReactNode) => (
    <button
      type="button"
      role="radio"
      aria-checked={view === value}
      title={label}
      onClick={() => update({ notesView: value })}
      className={`flex items-center gap-1 rounded-full px-2 py-0.5 text-[11.5px] transition-colors duration-150 ${view === value ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
    >
      {icon}
      {label}
    </button>
  )
  return (
    <div role="radiogroup" aria-label={L.notesLayout} className="flex shrink-0 rounded-full bg-hover p-0.5">
      {opt('knowledge', L.notesByTitle, <NotebookText className="size-3" aria-hidden />)}
      {opt('folders', L.folders, <FolderTree className="size-3" aria-hidden />)}
    </div>
  )
}

function NotesGroup({ project, place, actions }: { project: Project; place: string; actions: boolean }) {
  const view = useApp((s) => s.settings.notesView)
  const count = useFiles((s) => s.trees[project.id]?.files ?? null)
  useEffect(() => preloadEditor(), [])
  return (
    <Group place={place} id="notes" count={count} extra={<NotesLayout />}>
      {actions && (
      <div className="mb-1.5 flex items-center gap-1">
        <button type="button" onClick={openQuickOpen} className="flex flex-1 items-center gap-2 rounded-lg px-2 py-1 text-left text-[12.5px] text-muted hover:bg-hover hover:text-fg">
          <span>{L.quickOpen}</span> <kbd className="rounded bg-hover px-1 font-sans text-[11px]">{shortcutText('⌘P')}</kbd>
        </button>
        <NewNoteMenu project={project} compact />
      </div>
      )}
      {view === 'folders' ? <FileTree projectId={project.id} projectName={project.name} compact onOpen={(p) => openInPane(project.id, p)} /> : <NotesList project={project} />}
    </Group>
  )
}

/* ---------- T23a: Pinned ---------- */

const PIN_DRAG_PX = 4
const stem = (path: string) => baseName(path).replace(/\.md$/i, '')

/** Where a dragged pinned row lands: the first row whose middle is below the pointer (else the last). */
export function pinDropIndex(y: number, rects: { top: number; height: number }[], from: number): number {
  for (let i = 0; i < rects.length; i++) {
    if (y < rects[i].top + rects[i].height / 2) return i > from ? i - 1 : i
  }
  return rects.length - 1
}

/** The area's pinned notes (Rust's order), hidden when empty; above it, the quiet «… was deleted and
 *  unpinned» lines. Click opens like a row of Notes & files; drag or ⌥↑/⌥↓ reorders (not read-only). */
function PinnedGroup({ project, place }: { project: Project; place: string }) {
  const pid = project.id
  const api = useApp((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const view = usePins((s) => s.views[pid])
  const dismissed = usePins((s) => s.dismissed[pid])
  const tree = useFiles((s) => s.trees[pid])
  const current = useFiles((s) => s.open[pid] ?? null)
  const [focus, setFocus] = useState<string | null>(null)
  const [dragging, setDragging] = useState<number | null>(null)
  const refs = useRef(new Map<string, HTMLButtonElement>())
  const list = useRef<HTMLDivElement>(null)
  const dragEnded = useRef(false)
  const refocus = useRef<string | null>(null)
  const noteMenu = useNoteMenu(pid)
  useEffect(() => {
    if (!api) return
    usePins.getState().setApi(api)
    void usePins.getState().load(pid)
  }, [api, pid])
  // A row moved with ⌥↑/⌥↓ keeps the focus in its new place.
  useLayoutEffect(() => {
    const k = refocus.current
    if (!k) return
    refocus.current = null
    refs.current.get(k)?.focus()
  })
  const paths = view?.paths ?? []
  const notices = (view?.dropped ?? []).filter((p) => !(dismissed ?? []).includes(p))
  const stop = focus && paths.includes(focus) ? focus : current && paths.includes(current) ? current : (paths[0] ?? null)
  const pins = usePins.getState()

  const onKey = (e: KeyboardEvent, i: number) => {
    const down = e.key === 'ArrowDown'
    if (!down && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return
    e.preventDefault()
    if (e.altKey && (down || e.key === 'ArrowUp')) {
      const to = i + (down ? 1 : -1)
      if (!writable || to < 0 || to >= paths.length) return
      refocus.current = paths[i]
      void pins.move(pid, i, to)
      return
    }
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? paths.length - 1 : Math.max(0, Math.min(paths.length - 1, i + (down ? 1 : -1)))
    const p = paths[to]
    setFocus(p)
    refs.current.get(p)?.focus()
  }

  const onDragStart = (e: React.PointerEvent, from: number) => {
    if (!writable || e.button !== 0) return
    const startY = e.clientY
    let moved = false
    const rects = () => [...(list.current?.querySelectorAll<HTMLElement>('[data-pin-index]') ?? [])].map((r) => r.getBoundingClientRect())
    const onMove = (ev: PointerEvent) => {
      if (!moved && Math.abs(ev.clientY - startY) < PIN_DRAG_PX) return
      moved = true
      setDragging(from)
    }
    const end = () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', end)
      setDragging(null)
    }
    const onUp = (ev: PointerEvent) => {
      end()
      if (!moved) return
      dragEnded.current = true
      setTimeout(() => (dragEnded.current = false), 0)
      void usePins.getState().move(pid, from, pinDropIndex(ev.clientY, rects(), from))
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', end)
  }

  return (
    <>
      {notices.map((p) => (
        <p key={p} role="status" data-testid="pin-dropped" data-path={p} className="mb-2 flex items-center gap-1.5 px-2 text-[12.5px] text-muted">
          <span className="min-w-0 flex-1 truncate" title={p}>
            {T.unpinnedDeleted(stem(p))}
          </span>
          <button type="button" aria-label={L.dismiss} title={L.dismiss} onClick={() => pins.dismiss(pid, p)} className="grid size-5 shrink-0 place-items-center rounded text-muted hover:bg-hover hover:text-fg">
            <X className="size-3" aria-hidden />
          </button>
        </p>
      ))}
      {paths.length > 0 && (
        <Group place={place} id="pinned" count={paths.length}>
          <div ref={list} role="list" aria-label={L.pinned} data-dragging={dragging ?? undefined}>
            {paths.map((p, i) => {
              const node = tree ? nodeAt(tree.nodes, p) : undefined
              const title = node ? (node.kind === 'note' ? (node.title ?? node.name) : node.name) : /\.md$/i.test(p) ? stem(p) : baseName(p)
              return (
                <button
                  key={p}
                  ref={(el) => {
                    if (el) refs.current.set(p, el)
                    else refs.current.delete(p)
                  }}
                  type="button"
                  role="listitem"
                  data-testid="pinned-note"
                  data-path={p}
                  data-pin-index={i}
                  aria-current={p === current ? 'true' : undefined}
                  aria-setsize={paths.length}
                  aria-posinset={i + 1}
                  tabIndex={p === stop ? 0 : -1}
                  title={`${p}\n${writable ? P.pinnedReorderHint : P.pinsReadOnly}`}
                  onFocus={() => setFocus(p)}
                  onKeyDown={(e) => onKey(e, i)}
                  onPointerDown={(e) => onDragStart(e, i)}
                  onClick={(e) => {
                    if (dragEnded.current) dragEnded.current = false
                    else openInPane(pid, p, modKey(e))
                  }}
                  onContextMenu={(e) => noteMenu.open(e, p)}
                  className={`${row} h-7 ${p === current ? 'bg-active' : ''} ${dragging === i ? 'opacity-60' : ''}`}
                >
                  <FileIcon node={{ kind: node?.kind ?? (/\.md$/i.test(p) ? 'note' : 'file'), path: p }} className="size-3.5" />
                  <span className="min-w-0 flex-1 truncate">{title}</span>
                </button>
              )
            })}
          </div>
          {noteMenu.menu}
        </Group>
      )}
    </>
  )
}

/* ---------- MCP servers ---------- */

function McpRow({ place, entry, active }: { place: string; entry: McpEntry; active: string | null }) {
  const { state } = useMcpState(place, entry)
  const item = mcpItem(entry)
  const sub = `${entry.source === 'added' ? '' : `${entry.source} · `}${entry.transport} · ${state}`
  return <ItemRow place={place} item={item} active={active === item.ref} icon={<Plug className="size-3.5 shrink-0 text-muted" aria-hidden />} sub={sub} />
}

function McpGroup({ place }: { place: string }) {
  const map = useAgentic((s) => s.maps[place])
  const registry = useMcp((s) => s.registries[place])
  const error = useMcp((s) => s.errors[place] ?? null)
  const active = useActiveRef(place)
  const api = useApp((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const [adding, setAdding] = useState(false)
  useEffect(() => {
    // Children's effects run before the column's: the stores get the client here too.
    if (!api) return
    useAgentic.getState().setApi(api)
    useMcp.getState().setApi(api)
    if (!useAgentic.getState().maps[place]) void useAgentic.getState().load(place)
  }, [api, place])
  useEffect(() => {
    // The area's files changed (agentic-changed rereads the map): the repo servers may have too.
    if (api) void useMcp.getState().load(place)
  }, [api, place, map])
  const list = registry?.entries ?? []
  const add = (
    <button type="button" aria-label={L.addMcp} title={L.addMcp} disabled={!writable} onClick={() => setAdding(true)} className="shrink-0 rounded-lg p-1 text-muted hover:bg-hover hover:text-fg disabled:opacity-40">
      <Plus className="size-3.5" aria-hidden />
    </button>
  )
  return (
    <Group place={place} id="mcp" count={registry ? list.length : null} extra={add}>
      {error && <p className="px-2 text-[12.5px] text-muted">{error}</p>}
      {registry?.warning && <p className="px-2 text-[12.5px] text-muted">{registry.warning}</p>}
      {registry && list.length === 0 && (
        <p className="px-2 text-[12.5px] text-muted" title={P.noMcpServersDetail}>
          {P.noMcpServers}
        </p>
      )}
      <div role="list" aria-label={L.mcpServers}>
        {list.map((e) => (
          <McpRow key={e.id} place={place} entry={e} active={active} />
        ))}
      </div>
      {adding && (
        <AddMcpSheet
          projectId={place}
          onClose={(saved) => {
            setAdding(false)
            // T21d (I15 B3): the saved entry never takes the place of what is being read: a new tab next
            // to it, unless the active tab is an empty «New tab» (pinned or unsaved tabs are never replaced).
            if (saved && saved.areas.includes(place)) {
              const strip = useFiles.getState().tabs[place]
              const cur = strip?.items[strip.active]
              openItemInPane(place, mcpItem(saved), !!cur && !isEmptyTab(cur))
            }
          }}
        />
      )}
    </Group>
  )
}

/* ---------- Bot memories ---------- */

function MemoriesGroup({ place, bot }: { place: string; bot: boolean }) {
  const s = useKnowledge((k) => k.sources[place])
  const active = useActiveRef(place)
  const count = s ? s.memories.reduce((a, m) => a + m.items.length, 0) : null
  return (
    <Group place={place} id="memories" count={count}>
      {s && s.memories.length === 0 && !bot && <p className="px-2 text-[12.5px] text-muted">{P.noBotMemories}</p>}
      {s?.memories.map((m) => (
        <div key={m.botId} role="list" aria-label={T.memoriesOf(m.botName)} className="mb-1">
          {!bot && (
            <p className="flex items-center gap-1.5 px-2 pt-1 pb-0.5 text-[12px] text-muted">
              <Bot className="size-3" aria-hidden /> {m.botName}
            </p>
          )}
          {m.items.map((i) => (
            <ItemRow key={i.ref} place={place} item={{ kind: 'memory', ref: i.ref, title: `${i.title} · ${m.botName}` }} active={active === i.ref} icon={<ScrollText className="size-3.5 shrink-0 text-muted" aria-hidden />} />
          ))}
        </div>
      ))}
    </Group>
  )
}

/* ---------- Session & chat history ---------- */

const shortDate = (iso?: string) => (iso ? new Date(iso).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' }) : '')

function HistoryGroup({ place }: { place: string }) {
  const s = useKnowledge((k) => k.sources[place])
  const active = useActiveRef(place)
  const list = s?.history ?? []
  return (
    <Group place={place} id="history" count={s ? list.length : null}>
      {s && list.length === 0 && <p className="px-2 text-[12.5px] text-muted">{P.noHistory}</p>}
      <div role="list" aria-label={L.history}>
        {list.slice(0, LIST_LIMIT).map((h) => {
          const title = h.kind === 'chat' ? chatTitle(h.title) : h.title
          const icon = h.kind === 'chat' ? <MessageSquare className="size-3.5 shrink-0 text-muted" aria-hidden /> : <GitBranch className="size-3.5 shrink-0 text-muted" aria-hidden />
          return <ItemRow key={h.ref} place={place} item={{ kind: h.kind, ref: h.ref, title }} active={active === h.ref} icon={icon} sub={`${h.detail.replace(/^(Chat|Session)( · )?/, '')}${h.date ? ` ${shortDate(h.date)}` : ''}`.trim()} />
        })}
        {list.length > LIST_LIMIT && <p className="px-2 py-1 text-[12px] text-muted">{T.moreItems(list.length - LIST_LIMIT)}</p>}
      </div>
    </Group>
  )
}

/* ---------- The column ---------- */

/** The four groups of an area (`bot`: a bot's own place, its folder and memories). `actions`: Quick open
 *  and New note on top of the notes (in sidebar 2; the pane has them in its new-tab view). */
/** T18d: the Ask tab of an area (one per area). */
export const askItem = (place: string): TabItem => ({ kind: 'ask', ref: `ask:${place}`, title: L.ask })

export function KnowledgeSources({ project, bot = false, actions = false }: { project: Project; bot?: boolean; actions?: boolean }) {
  const place = project.id
  const api = useApp((s) => s.api)
  // Chats and Sessions that change (new chat, finished Session) refresh the history.
  const chats = useChats((s) => s.indexes[place])
  const sessions = useWork((s) => s.sessions[place])
  const error = useKnowledge((s) => s.errors[place] ?? null)
  useEffect(() => {
    if (!api) return
    useKnowledge.getState().setApi(api)
    useAgentic.getState().setApi(api)
    useMcp.getState().setApi(api)
    useFiles.getState().setApi(api)
  }, [api])
  useEffect(() => {
    if (api) void useKnowledge.getState().load(place)
  }, [api, place, chats, sessions])
  const groups = bot ? BOT_GROUPS : AREA_GROUPS
  return (
    <nav aria-label={L.knowledgeSources} data-testid="knowledge-sources" data-place={place} className="min-w-0">
      <div className="flex items-start gap-1.5">
        <div className="min-w-0 flex-1">
          <SearchField place={place} />
        </div>
        {!bot && (
          <button
            type="button"
            data-testid="ask-open"
            title={L.askTheArea}
            onClick={(e) => openItemInPane(place, askItem(place), modKey(e))}
            className="flex shrink-0 items-center gap-1 rounded-xl border border-line bg-panel px-2.5 py-1.5 text-[13px] hover:bg-hover"
          >
            <Sparkles className="size-3.5 text-accent" aria-hidden /> {L.ask}
          </button>
        )}
      </div>
      {error && (
        <p role="alert" className="mb-2 flex items-center gap-1.5 px-2 text-[12.5px] text-muted">
          <History className="size-3.5" aria-hidden /> {error}
        </p>
      )}
      {!bot && <PinnedGroup project={project} place={place} />}
      {groups.map((g) =>
        g === 'notes' ? (
          <NotesGroup key={g} project={project} place={place} actions={actions} />
        ) : g === 'mcp' ? (
          <McpGroup key={g} place={place} />
        ) : g === 'memories' ? (
          <MemoriesGroup key={g} place={place} bot={bot} />
        ) : (
          <HistoryGroup key={g} place={place} />
        ),
      )}
    </nav>
  )
}

