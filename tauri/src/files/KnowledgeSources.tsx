// T18a: the Knowledge section's source groups, in the pane's left column (or in sidebar 2 when its
// Knowledge tab is open): Notes & files, MCP servers, Bot memories, Session & chat history. Each group
// folds and shows its count. Notes open in the tab strip as before; the other items open there
// read-only. A bot's own place shows its folder and its memories. T18b: the MCP group lists the
// registry (servers added in Cortex plus those in the area's files) and has «Add MCP». T18c: a search
// field on top opens the knowledge search (⇧⌘F).

import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { Bot, ChevronRight, FolderTree, GitBranch, History, MessageSquare, NotebookText, Plug, Plus, ScrollText, Sparkles } from 'lucide-react'
import type { McpEntry, Project, TreeNode } from '../ipc/types'
import { AddMcpSheet } from '../mcp/AddMcpSheet'
import { mcpItem, useMcpState } from '../mcp/entry'
import { useAgentic } from '../state/agentic'
import { useApp } from '../state/store'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useMcp } from '../state/mcp'
import { AREA_GROUPS, BOT_GROUPS, useKnowledge, type SourceGroup } from '../state/knowledge'
import { useWork } from '../state/work'
import { chatTitle, L, P, T } from '../ui/labels'
import { FileIcon, FileTree } from './FileTree'
import { NewNoteMenu, openInPane, openItemInPane, openQuickOpen, preloadEditor } from './FilesPane'
import { SearchField } from './KnowledgeSearch'
import { collectNotes } from './tree'
import type { TabItem } from './tabs'

/** Rows shown per list before «N more»: with thousands of files the column stays light. */
export const LIST_LIMIT = 200

const GROUP_LABEL: Record<SourceGroup, string> = { notes: L.notesAndFiles, mcp: L.mcpServers, memories: L.botMemories, history: L.history }

const row = 'flex w-full min-w-0 items-center gap-2 rounded-lg px-2 py-1 text-left text-[13px] hover:bg-hover'

function Group({ place, id, count, children, extra }: { place: string; id: SourceGroup; count: number | null; children: ReactNode; extra?: ReactNode }) {
  const open = useKnowledge((s) => !(s.collapsed[place] ?? []).includes(id))
  return (
    <section data-testid="source-group" data-group={id} aria-label={GROUP_LABEL[id]} className="mb-3">
      <div className="flex items-center gap-1">
        <button type="button" aria-expanded={open} onClick={() => useKnowledge.getState().toggle(place, id)} className="flex min-w-0 flex-1 items-center gap-1.5 rounded-lg px-1.5 py-1 text-left text-[12.5px] font-medium text-muted hover:bg-hover hover:text-fg">
          <ChevronRight className={`size-3.5 shrink-0 transition-transform duration-150 ${open ? 'rotate-90' : ''}`} aria-hidden />
          <span className="min-w-0 flex-1 truncate" data-nav>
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
      onClick={(e) => openItemInPane(place, item, e.metaKey)}
      className={`${row} ${active ? 'bg-active' : ''}`}
    >
      {icon}
      <span className="min-w-0 flex-1 truncate">{item.title}</span>
      {sub && <span className="shrink-0 text-[11.5px] text-muted">{sub}</span>}
    </button>
  )
}

/* ---------- Notes & files ---------- */

function NotesList({ project }: { project: Project }) {
  const pid = project.id
  const tree = useFiles((s) => s.trees[pid])
  const error = useFiles((s) => s.treeErrors[pid] ?? null)
  const current = useFiles((s) => s.open[pid] ?? null)
  useEffect(() => {
    if (!tree) void useFiles.getState().loadTree(pid)
  }, [pid, tree])
  const { notes, others } = useMemo(() => {
    const nodes = tree?.nodes ?? []
    const others: TreeNode[] = []
    const walk = (ns: TreeNode[]) => {
      for (const n of ns) {
        if (n.dir) walk(n.children ?? [])
        else if (n.kind !== 'note') others.push(n)
      }
    }
    walk(nodes)
    return { notes: collectNotes(nodes), others }
  }, [tree])
  if (error) return <p className="px-2 text-[12.5px] text-muted">{error}</p>
  if (!tree) return <p className="px-2 text-[12.5px] text-muted" aria-busy="true">{L.loading}</p>
  const file = (n: TreeNode, label: string) => (
    <button
      key={n.path}
      type="button"
      data-testid="knowledge-note"
      data-path={n.path}
      aria-current={n.path === current ? 'true' : undefined}
      title={n.path}
      onClick={(e) => openInPane(pid, n.path, e.metaKey)}
      className={`${row} ${n.path === current ? 'bg-active' : ''}`}
    >
      <FileIcon node={n} className="size-3.5" />
      <span className="min-w-0 flex-1 truncate">{label}</span>
    </button>
  )
  return (
    <div role="list" aria-label={L.notesAndFiles}>
      {notes.slice(0, LIST_LIMIT).map((n) => file(n, n.title ?? n.name))}
      {notes.length > LIST_LIMIT && <p className="px-2 py-1 text-[12px] text-muted">{T.moreItems(notes.length - LIST_LIMIT)}</p>}
      {others.length > 0 && <p className="mt-2 px-2 pb-0.5 text-[11.5px] tracking-wide text-muted uppercase">{L.otherFiles}</p>}
      {others.slice(0, LIST_LIMIT).map((n) => file(n, n.path))}
      {others.length > LIST_LIMIT && <p className="px-2 py-1 text-[12px] text-muted">{T.moreItems(others.length - LIST_LIMIT)}</p>}
    </div>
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
          <span>{L.quickOpen}</span> <kbd className="rounded bg-hover px-1 font-sans text-[11px]">⌘P</kbd>
        </button>
        <NewNoteMenu project={project} compact />
      </div>
      )}
      {view === 'folders' ? <FileTree projectId={project.id} projectName={project.name} compact onOpen={(p) => openInPane(project.id, p)} /> : <NotesList project={project} />}
    </Group>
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
      {registry && list.length === 0 && <p className="px-2 text-[12.5px] text-muted">{P.noMcpServers}</p>}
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
            if (saved && saved.areas.includes(place)) openItemInPane(place, mcpItem(saved), false)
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
    <nav aria-label={L.knowledgeSources} data-testid="knowledge-sources" className="min-w-0">
      <div className="flex items-start gap-1.5">
        <div className="min-w-0 flex-1">
          <SearchField place={place} />
        </div>
        {!bot && (
          <button
            type="button"
            data-testid="ask-open"
            title={L.askTheArea}
            onClick={(e) => openItemInPane(place, askItem(place), e.metaKey)}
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

