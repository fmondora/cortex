// T22d (I18): reopen where you left off for every view added after T11. One test per gap the audit
// found (each fails without the fix), plus the proofs for the rows the audit found already restored
// (the README's audit table names each test). Fake in-memory backend: the «restart» is a new launch
// with the state the backend saved (as in t11.test.tsx).
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { beforeEach, describe, expect, it } from 'vitest'

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof ResizeObserver

import { Shell } from '../App'
import { CORTEX_OWNER, CORTEX_PLACE } from '../chat/cortexRoute'
import type { AgenticMap, AppStateFile, BootInfo, Conversation, PipelineView, RunView, SavedLayout, SessionView } from '../ipc/types'
import { isAppStateFile, isAppStatePatch, isBootInfo } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useKnowledge } from '../state/knowledge'
import { placeStateNow } from '../state/resume'
import { initialSelection, useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, T } from '../ui/labels'
import { conversation, emptyState, fakeBackend, makeBoot, makeBot, msg, resetStore, sessionView, THREE } from './helpers'

const A = THREE[0].id
const B = THREE[1].id
const RUN = '20261207-110000-2f99'
const CHAT = '11111111-2222-4333-8444-555555555555'
const CORTEX_CHAT = '22222222-3333-4444-8555-666666666666'
const SESSION = '33333333-4444-4555-8666-777777777777'
const sample = <T,>(name: string): T => JSON.parse(readFileSync(join(process.cwd(), 'ipc-samples', name), 'utf8')) as T

beforeEach(() => resetStore())

type Opts = { state?: AppStateFile; chats?: Conversation[]; sessions?: SessionView[]; files?: Record<string, string>; boot?: Partial<BootInfo>; pipeline?: boolean; bot?: boolean }

const FILES = { 'README.md': '# Readme\n', 'docs/a.md': '# A\n', 'docs/b.md': '# B\n', 'docs/deep/c.md': '# C\n' }

function start(opts: Opts = {}) {
  const boot = makeBoot({ state: opts.state ?? emptyState(), ...opts.boot })
  const bots = opts.bot ? [makeBot(0, { enabledProjects: [A] })] : []
  const be = fakeBackend(boot, opts.chats ?? [], opts.sessions ?? [], [], [], opts.files ?? FILES, bots)
  if (opts.pipeline) {
    const map = sample<AgenticMap>('agentic-map.json')
    be.agentic.maps.set(A, { ...map, placeId: A, pipelines: [{ id: 'consegna', name: 'Prova consegna', path: '.cortex/pipelines/consegna/pipeline.json', steps: 3, gates: 2 }] })
    const view = sample<PipelineView>('pipeline-view.json')
    const run = sample<RunView>('run-view.json')
    view.current = run
    be.pipes.runs.set(run.record.id, run)
    be.pipes.views.set(`${A}|consegna`, view)
  }
  act(() => useApp.getState().init(boot, be.api))
  render(<Shell />)
  return be
}

/** The «restart»: everything shuts down and starts again with the state saved by the backend. */
function restart(prev: ReturnType<typeof start>, opts: Omit<Opts, 'state'> = {}) {
  const state = structuredClone(prev.appState)
  cleanup()
  resetStore()
  return start({ ...opts, state })
}

const saved = async (be: ReturnType<typeof start>, pred: (s: AppStateFile) => boolean) => waitFor(() => expect(pred(be.appState)).toBe(true))
const at = (place: string, pane = 'agents'): AppStateFile => ({ ...emptyState(), location: { kind: 'project', id: place }, projects: { [place]: { pane } } })

describe('gap 1: the Agents pane reopens on the pipeline, run and node', () => {
  it('a pipeline with its run and node survives a restart', async () => {
    const be = start({ state: at(A), pipeline: true })
    act(() => useAgentic.getState().go(A, { type: 'pipeline', id: 'consegna', run: RUN, node: 'eng' }))
    await saved(be, (s) => s.projects[A]?.agentsPage?.node === 'eng')
    expect(be.appState.projects[A].agentsPage).toEqual({ type: 'pipeline', id: 'consegna', run: RUN, node: 'eng' })
    restart(be, { pipeline: true })
    await waitFor(() => expect(useAgentic.getState().page[A]).toEqual({ type: 'pipeline', id: 'consegna', run: RUN, node: 'eng' }))
    expect(await screen.findByTestId('pipeline-page')).toHaveAttribute('data-pipeline', 'consegna')
    expect(screen.queryByTestId('restore-notice')).toBeNull()
  })

  it('a pipeline that is gone opens the pipeline list, with the quiet line', async () => {
    start({ state: { ...at(A), projects: { [A]: { pane: 'agents', agentsPage: { type: 'pipeline', id: 'gone', run: RUN } } } }, pipeline: true })
    await waitFor(() => expect(useAgentic.getState().page[A]).toEqual({ type: 'map' }))
    expect(screen.getByTestId('restore-notice')).toHaveTextContent(T.pipelineGone('gone'))
    expect(screen.queryByRole('alertdialog')).toBeNull()
  })

  it('a run that is gone opens the pipeline list; a node that is gone, the run without it', async () => {
    start({ state: { ...at(A), projects: { [A]: { pane: 'agents', agentsPage: { type: 'pipeline', id: 'consegna', run: '20200101-000000-dead', node: 'eng' } } } }, pipeline: true })
    await waitFor(() => expect(useAgentic.getState().page[A]).toEqual({ type: 'map' }))
    expect(screen.getByTestId('restore-notice')).toHaveTextContent(T.runGone('20200101-000000-dead'))
    cleanup()
    resetStore()
    start({ state: { ...at(A), projects: { [A]: { pane: 'agents', agentsPage: { type: 'pipeline', id: 'consegna', run: RUN, node: 'no-such-node' } } } }, pipeline: true })
    await waitFor(() => expect(useAgentic.getState().page[A]).toEqual({ type: 'pipeline', id: 'consegna', run: RUN }))
  })

  it('an agent whose file is gone opens the map; «Read with AI» is never saved (it would start a turn)', async () => {
    const be = start({ state: { ...at(A), projects: { [A]: { pane: 'agents', agentsPage: { type: 'agent', path: '.claude/agents/gone.md' } } } }, pipeline: true })
    await waitFor(() => expect(useAgentic.getState().page[A]).toEqual({ type: 'map' }))
    expect(screen.getByTestId('restore-notice')).toHaveTextContent(T.agentGone('.claude/agents/gone.md'))
    act(() => useAgentic.getState().go(A, { type: 'read' }))
    await saved(be, (s) => s.projects[A] !== undefined && s.projects[A].agentsPage === undefined)
  })
})

describe('gap 2: Settings reopens open, on its section', () => {
  it('open on Terminal: after a restart it is open on Terminal', async () => {
    const be = start({ state: at(A, 'chat') })
    act(() => useApp.getState().setSettingsOpen(true))
    fireEvent.click(within(await screen.findByRole('tablist', { name: 'Settings sections' })).getByRole('tab', { name: L.terminal }))
    await saved(be, (s) => s.settingsPane?.section === 'terminal' && s.settingsPane.open)
    restart(be)
    const dialog = await screen.findByRole('dialog', { name: L.settings })
    expect(within(dialog).getByRole('tab', { name: L.terminal })).toHaveAttribute('aria-selected', 'true')
  })

  it('a section this build does not know opens Settings on its first section', async () => {
    start({ state: { ...at(A, 'chat'), settingsPane: { open: true, section: 'futureSection' } } })
    const dialog = await screen.findByRole('dialog', { name: L.settings })
    expect(within(dialog).getByRole('tab', { name: L.appearance })).toHaveAttribute('aria-selected', 'true')
  })
})

describe('gap 3: quick open keeps its recents, in order', () => {
  it('the recents come back in the same order, even after the tabs reopen', async () => {
    const be = start({ state: at(A, 'files') })
    for (const p of ['docs/deep/c.md', 'README.md', 'docs/b.md', 'docs/a.md']) act(() => useFiles.getState().openFile(A, p))
    // Back to an older tab: the strip changes, the recents move it first.
    act(() => useFiles.getState().openFile(A, 'docs/deep/c.md'))
    const want = useFiles.getState().recents[A]
    expect(want[0]).toBe('docs/deep/c.md')
    await saved(be, (s) => JSON.stringify(s.projects[A]?.recents) === JSON.stringify(want))
    restart(be)
    await waitFor(() => expect(useFiles.getState().open[A]).toBe('docs/deep/c.md'))
    await waitFor(() => expect(useFiles.getState().recents[A]).toEqual(want))
  })
})

describe('gap 4 and 5: the Knowledge groups and tree folders stay as they were', () => {
  it('folded groups and open folders survive a restart', async () => {
    const be = start({ state: at(A, 'files'), bot: true })
    await screen.findAllByTestId('source-group')
    act(() => useKnowledge.getState().toggle(A, 'history'))
    act(() => useKnowledge.getState().toggle(A, 'memories'))
    act(() => useFiles.getState().setExpanded(A, () => new Set(['d:docs', 'd:docs/deep'])))
    await saved(be, (s) => s.projects[A]?.collapsedGroups?.length === 2 && s.projects[A]?.treeExpanded?.length === 2)
    expect(be.appState.projects[A].collapsedGroups).toEqual(['history', 'memories'])
    expect(be.appState.projects[A].treeExpanded).toEqual(['d:docs', 'd:docs/deep'])
    restart(be, { bot: true })
    expect(useKnowledge.getState().collapsed[A]).toEqual(['history', 'memories'])
    expect([...(useFiles.getState().expanded[A] ?? [])].sort()).toEqual(['d:docs', 'd:docs/deep'])
    const group = (id: string) => screen.getAllByTestId('source-group').find((g) => g.dataset.group === id)!
    await waitFor(() => expect(within(group('history')).getByRole('button', { expanded: false })).toBeInTheDocument())
    expect(within(group('notes')).getAllByRole('button', { expanded: true }).length).toBeGreaterThan(0)
  })

  it('«all folded» is remembered as such, not as the default', async () => {
    const be = start({ state: at(A, 'files') })
    act(() => useFiles.getState().setExpanded(A, () => new Set()))
    await saved(be, (s) => Array.isArray(s.projects[A]?.treeExpanded))
    expect(be.appState.projects[A].treeExpanded).toEqual([])
    restart(be)
    expect(useFiles.getState().expanded[A]?.size).toBe(0)
  })
})

describe('gap 6: the open note is scrolled into view in the Knowledge list', () => {
  it('a restored note far down the list is revealed (and rendered) at the first paint of the list', async () => {
    const files: Record<string, string> = {}
    for (let i = 0; i < 200; i++) files[`n${String(i).padStart(3, '0')}.md`] = `# Note ${String(i).padStart(3, '0')}\n`
    start({ state: { ...at(A, 'files'), projects: { [A]: { pane: 'files', file: 'n180.md', tabs: { items: [{ path: 'n180.md', pinned: false }], active: 0 } } } }, files })
    // The column scrolls (no CSS in the tests: say so inline), 300 px tall.
    const col = screen.getByTestId('sidebar2-content')
    col.style.overflowY = 'auto'
    Object.defineProperty(col, 'clientHeight', { configurable: true, get: () => 300 })
    await waitFor(() => expect(useFiles.getState().open[A]).toBe('n180.md'))
    const row = await waitFor(() => {
      const r = col.querySelector('[data-testid="knowledge-note"][data-path="n180.md"]')
      expect(r).not.toBeNull()
      return r!
    })
    expect(row).toHaveAttribute('aria-current', 'true')
    expect(col.scrollTop).toBeGreaterThan(0)
  })
})

describe('gap 6 (Folders view): the open file is scrolled into view in the tree', () => {
  it('a restored file deep in an open folder is revealed at the first paint of the tree', async () => {
    const files: Record<string, string> = {}
    for (let i = 0; i < 200; i++) files[`src/f${String(i).padStart(3, '0')}.txt`] = 'x\n'
    const settings = { ...makeBoot().settings, notesView: 'folders' as const }
    start({ state: { ...at(A, 'files'), projects: { [A]: { pane: 'files', file: 'src/f190.txt', treeExpanded: ['d:src'], tabs: { items: [{ path: 'src/f190.txt', pinned: false }], active: 0 } } } }, files, boot: { settings } })
    const col = screen.getByTestId('sidebar2-content')
    col.style.overflowY = 'auto'
    Object.defineProperty(col, 'clientHeight', { configurable: true, get: () => 300 })
    await waitFor(() => expect(useFiles.getState().open[A]).toBe('src/f190.txt'))
    // jsdom has no layout, so the windowed rows cannot follow the scroll here (the smoke checks the row
    // on screen in the WebView): the column scrolled down to the file's row (row 191 of 201).
    await waitFor(() => expect(col.scrollTop).toBeGreaterThan(150 * 20))
  })
})

describe('gap 7: the Cortex chat as the last place, on the same conversation', () => {
  const cortexChats = () => [conversation('C0C7E400-1111-4000-8000-000000000001', CORTEX_OWNER, [msg('m1', 'user', 'first')], { updatedAt: '2026-12-08T10:00:00Z' }), conversation(CORTEX_CHAT, CORTEX_OWNER, [msg('m2', 'user', 'older')], { updatedAt: '2026-12-01T10:00:00Z' })]

  it('the Cortex chat on an older conversation: after a restart, the same', async () => {
    const be = start({ state: at(A, 'chat'), chats: cortexChats() })
    act(() => useApp.getState().select({ kind: 'cortex' }))
    await waitFor(() => expect(useChats.getState().current[CORTEX_PLACE]).toBeDefined())
    await act(() => useChats.getState().openChat(CORTEX_PLACE, CORTEX_CHAT))
    await saved(be, (s) => s.cortexChat?.open === true && s.cortexChat.chatID === CORTEX_CHAT)
    // The older builds' place stays the last one they can read.
    expect(be.appState.location).toEqual({ kind: 'project', id: A })
    restart(be, { chats: cortexChats() })
    expect(useApp.getState().selection).toEqual({ kind: 'cortex' })
    await waitFor(() => expect(useChats.getState().current[CORTEX_PLACE]).toBe(CORTEX_CHAT))
    // Leaving it is saved too.
    act(() => useApp.getState().select({ kind: 'project', id: B }))
    await waitFor(() => expect(useApp.getState().selection.kind).toBe('project'))
  })

  it('leaving the Cortex chat clears «open»; the initial place then follows `location`', async () => {
    const be = start({ state: { ...at(A, 'chat'), cortexChat: { open: true } }, chats: cortexChats() })
    expect(useApp.getState().selection).toEqual({ kind: 'cortex' })
    act(() => useApp.getState().select({ kind: 'project', id: B }))
    await saved(be, (s) => s.cortexChat?.open === false && s.location?.id === B)
    expect(initialSelection(THREE, makeBoot().settings, be.appState)).toEqual({ kind: 'project', id: B })
  })
})

describe('gap 8: a newer build’s keys are not lost by this one', () => {
  it('unknown keys pass the boot check and go back to Rust with the place', async () => {
    const state = { ...at(A, 'files'), futureTop: { a: 1 }, projects: { [A]: { pane: 'files', futureView: { zoom: 2 } } } } as AppStateFile
    expect(isAppStateFile(state)).toBe(true)
    expect(isBootInfo(makeBoot({ state }))).toBe(true)
    const be = start({ state })
    act(() => useWork.getState().setPane(A, 'chat'))
    await saved(be, (s) => s.projects[A]?.pane === 'chat')
    expect(be.appState.projects[A].futureView).toEqual({ zoom: 2 })
    expect(isAppStatePatch({ places: { [A]: placeStateNow(A) } })).toBe(true)
  })

  it('the samples carry every new key and pass the validators', () => {
    const s = sample<AppStateFile>('app-state.json')
    expect(isAppStateFile(s)).toBe(true)
    expect(s.settingsPane).toBeDefined()
    expect(s.cortexChat).toBeDefined()
    expect(Object.values(s.projects)[0].agentsPage).toBeDefined()
    expect(isAppStatePatch(sample('app-state-patch.json'))).toBe(true)
  })
})

describe('rows already restored (proofs for the audit table)', () => {
  it('typed tabs of every kind (note, Ask, MCP, memory, chat, Session) survive a restart', async () => {
    const BOTID = makeBot(0).config.id.toUpperCase()
    const layout: SavedLayout = {
      panes: [
        { tabs: [{ kind: 'note', ref: 'README.md', pinned: false }, { kind: 'ask', ref: `ask:${A}`, pinned: false, title: 'Ask' }], active: 1 },
        {
          tabs: [
            { kind: 'mcp', ref: 'mcp:.mcp.json#docs', pinned: false, title: 'docs' },
            { kind: 'memory', ref: `memory:${BOTID}:SOUL.md`, pinned: false, title: 'SOUL.md' },
            { kind: 'chat', ref: `chat:${CHAT}`, pinned: false, title: 'Plan' },
            { kind: 'session', ref: `session:${SESSION}`, pinned: false, title: 'Refactor' },
          ],
          active: 2,
        },
      ],
      split: { dir: 'row', ratio: 400, a: 0, b: 1 },
      active: 1,
    }
    const state: AppStateFile = { ...at(A, 'files'), projects: { [A]: { pane: 'files', tabs: { items: [{ path: 'README.md', pinned: false }], active: 0 }, knowledgeLayout: layout } } }
    start({ state, pipeline: true, bot: true, chats: [conversation(CHAT, A, [msg('x', 'user', 'Plan')])], sessions: [sessionView(SESSION, A, { title: 'Refactor', status: 'waiting' })] })
    await waitFor(() => expect(useFiles.getState().layouts[A]?.panes.length).toBe(2))
    const kinds = () => useFiles.getState().layouts[A].panes.map((p) => p.strip.items.map((t) => t.item?.kind ?? (t.path ? 'note' : 'new')))
    await waitFor(() => expect(kinds()).toEqual([['note', 'ask'], ['mcp', 'memory', 'chat', 'session']]))
    expect(placeStateNow(A).knowledgeLayout).toEqual(layout)
  })

  it('each area and bot keeps its own pane; bots, Attention and Running come back as the last place', async () => {
    const bot = makeBot(0)
    const be = start({ state: at(A, 'chat'), bot: true })
    act(() => useWork.getState().setPane(A, 'terminal'))
    act(() => useWork.getState().setPane(`bot:${bot.config.id}`, 'settings'))
    act(() => useApp.getState().select({ kind: 'bot', id: bot.config.id }))
    await saved(be, (s) => s.location?.kind === 'bot' && s.bots[bot.config.id]?.pane === 'settings')
    restart(be, { bot: true })
    expect(useApp.getState().selection).toEqual({ kind: 'bot', id: bot.config.id })
    expect(useWork.getState().pane[`bot:${bot.config.id}`]).toBe('settings')
    expect(useWork.getState().pane[A]).toBe('terminal')
    for (const kind of ['bots', 'attention', 'running'] as const) {
      expect(initialSelection(THREE, makeBoot().settings, { ...emptyState(), location: { kind } })).toEqual({ kind })
    }
  })

  it('sidebar 2 closed (a setting in tauri-settings.json) comes back closed', () => {
    start({ state: at(A, 'chat'), boot: { settings: { ...makeBoot().settings, sidebar2Collapsed: true } } })
    expect(screen.getByTestId('sidebar2')).toHaveAttribute('data-open', 'false')
  })

  it('the restored chat opens at the bottom', async () => {
    const many = Array.from({ length: 40 }, (_, i) => msg(`M${i}`, i % 2 ? 'assistant' : 'user', `message ${i}`))
    // Every element is 4000 px tall inside (jsdom has no layout); put back afterwards.
    Object.defineProperty(HTMLElement.prototype, 'scrollHeight', { configurable: true, get: () => 4000 })
    try {
      start({ state: { ...at(A, 'chat'), projects: { [A]: { pane: 'chat', chatID: CHAT } } }, chats: [conversation(CHAT, A, many), conversation('99999999-2222-4333-8444-555555555555', A, [msg('n', 'user', 'newer')], { updatedAt: '2026-12-09T10:00:00Z' })] })
      await waitFor(() => expect(useChats.getState().current[A]).toBe(CHAT))
      const sc = await screen.findByTestId('message-scroller')
      await waitFor(() => expect(sc.scrollTop).toBe(4000))
    } finally {
      delete (HTMLElement.prototype as { scrollHeight?: number }).scrollHeight
    }
  })
})
