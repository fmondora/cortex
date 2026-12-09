// CORTEX_SMOKE=resume-all (T22d, debug only): reopen where you left off for every view. Four launches
// with the same data folder in /tmp (fixtures by `scripts/smoke-t22d.sh`); `CORTEX_SMOKE_PHASE` says
// which one this is.
// 1. A rich state: area «alfa» on Knowledge, split, the right pane focused with an Ask, an MCP and a note
//    tab, groups folded, folders open, quick open's recents, a live `/bin/sh` terminal selected; «beta»
//    on Agents, a pipeline with its run and node; «gamma» on its open Session; the bot «Reviewer» on an
//    older chat (at the bottom), Settings open on Terminal, sidebar 2 at 360 px, the bot as last place.
//    The UI snapshot (every store value that makes a place, plus what is on screen) goes to Rust, which
//    writes the state and quits.
// 2. Every place is opened again (that is when a place restores) and the same snapshot taken; Rust adds
//    the processes started (none may be). The script compares both snapshots and both state files.
// 3. The crash pass: «alfa» picked as the last place; the script kills this instance once the state on
//    disk says so.
// 4. Where it reopened.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { isAtBottom } from '../chat/MessageList'
import { askItem } from '../files/KnowledgeSources'
import { toSavedLayout } from '../files/layout'
import { toSaved } from '../files/tabs'
import { mcpItem } from '../mcp/entry'
import { useAgentic } from '../state/agentic'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useKnowledge } from '../state/knowledge'
import { flushStateSync } from '../state/resume'
import { useApp } from '../state/store'
import { pausedLabel, useWork } from '../state/work'
import { L } from '../ui/labels'

/** The fixture's ids (the script writes them). */
export const RESUME_FIXTURE = {
  alfa: '7A1F0000-1111-4222-8333-000000000001',
  beta: '7A1F0000-1111-4222-8333-000000000002',
  gamma: '7A1F0000-1111-4222-8333-000000000003',
  bot: 'B07B07B0-2222-4333-8444-000000000001',
  chat: 'C4A70000-2222-4333-8444-000000000001',
  session: '5E5510A0-2222-4333-8444-000000000001',
  pipeline: 'fonderia-cloudflare',
  run: '20261209-090000-a1b2',
  node: 'eng',
  note: 'notes/n070.md',
} as const

const F = RESUME_FIXTURE
const BOT_PLACE = `bot:${F.bot}`
const PLACES = [F.alfa, F.beta, F.gamma, BOT_PLACE]

/** Waits for `cond`, rechecking on every DOM change and every 10 ms (timers are slow when hidden). */
function until(what: string, cond: () => boolean, ms = 20_000): Promise<void> {
  if (cond()) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const done = (err?: Error) => {
      obs.disconnect()
      clearInterval(iv)
      clearTimeout(to)
      if (err) reject(err)
      else resolve()
    }
    const check = () => {
      try {
        if (cond()) done()
      } catch {
        // Not there yet.
      }
    }
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true, attributes: true })
    const iv = setInterval(check, 10)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

const q = <T extends Element = HTMLElement>(sel: string) => document.querySelector<T>(sel)

/** The open note's row is in the Knowledge list and inside its visible part. */
function noteInView(path: string): boolean {
  const col = q('[data-testid="sidebar2-content"]')
  const row = col?.querySelector<HTMLElement>(`[data-testid="knowledge-note"][data-path="${CSS.escape(path)}"]`)
  if (!col || !row || row.getAttribute('aria-current') !== 'true') return false
  const a = col.getBoundingClientRect()
  const b = row.getBoundingClientRect()
  return b.top >= a.top - 1 && b.bottom <= a.bottom + 1
}

function chatAtBottom(): boolean {
  const sc = q('[data-testid="message-scroller"]')
  return !!sc && sc.scrollHeight > sc.clientHeight && isAtBottom(sc)
}

function settingsSectionShown(): string | null {
  const dialog = q(`[role="dialog"][aria-label="${L.settings}"]`)
  return dialog?.querySelector('[role="tab"][aria-selected="true"]')?.textContent ?? null
}

/** Every store value that makes the places, and the app-wide ones. */
function storeSnapshot() {
  const a = useApp.getState()
  const w = useWork.getState()
  const f = useFiles.getState()
  const c = useChats.getState()
  const k = useKnowledge.getState()
  const ag = useAgentic.getState()
  const places: Record<string, unknown> = {}
  for (const p of PLACES) {
    const layout = f.layouts[p]
    places[p] = {
      pane: w.pane[p] ?? null,
      terminal: w.currentTerminal[p] ?? null,
      session: w.pane[p] === 'session' ? (w.currentSession[p] ?? null) : null,
      chat: c.current[p] ?? null,
      open: f.open[p] ?? null,
      side: f.side[p] ?? null,
      tabs: toSaved(f.tabs[p]),
      layout: layout ? toSavedLayout(layout) : null,
      focusedPane: layout ? layout.panes.findIndex((x) => x.id === layout.active) : null,
      treeExpanded: [...(f.expanded[p] ?? [])].sort(),
      collapsedGroups: k.collapsed[p] ?? [],
      recents: f.recents[p] ?? [],
      agentsPage: ag.page[p] ?? null,
    }
  }
  return {
    selection: a.selection,
    settingsOpen: a.settingsOpen,
    settingsSection: a.settingsSection,
    sidebar2Width: a.settings.sidebar2Width ?? null,
    sidebar2Collapsed: a.settings.sidebar2Collapsed,
    notesView: a.settings.notesView,
    places,
  }
}

const select = (sel: Parameters<ReturnType<typeof useApp.getState>['select']>[0]) => useApp.getState().select(sel)

async function setUp(api: IpcClient, dom: Record<string, unknown>) {
  const f = () => useFiles.getState()
  const w = () => useWork.getState()
  // alfa: the layout first (sidebar 2 on the chat), then Knowledge, so the list opens on the note as a
  // restored place does.
  select({ kind: 'project', id: F.alfa })
  w().setPane(F.alfa, 'chat')
  for (const p of ['docs/a.md', 'docs/b.md', 'README.md']) f().openFile(F.alfa, p)
  f().openFile(F.alfa, 'docs/deep/c.md', false, { newTab: true })
  if (!f().splitPane(F.alfa, 'row')) throw new Error('split refused')
  f().openItem(F.alfa, askItem(F.alfa))
  const reg = await api.mcpRegistry(F.alfa)
  const mcp = reg.entries.find((e) => e.name === 'docs')
  if (!mcp) throw new Error('no MCP entry in alfa')
  f().openItem(F.alfa, mcpItem(mcp), { newTab: true })
  f().openFile(F.alfa, F.note, false, { newTab: true })
  useKnowledge.getState().toggle(F.alfa, 'history')
  useKnowledge.getState().toggle(F.alfa, 'memories')
  f().setExpanded(F.alfa, () => new Set(['d:docs', 'd:docs/deep', 'd:notes']))
  const info = await api.openTerminal(F.alfa, 'shell', {}, 80, 24, false, () => undefined)
  await w().loadTerminals(F.alfa)
  w().selectTerminal(F.alfa, info.terminal.id)
  w().setPane(F.alfa, 'files')
  await until('alfa: the note in view in the list', () => noteInView(F.note))
  dom.alfa = { noteInView: noteInView(F.note) }

  // beta: Agents, the pipeline with its run and a node.
  select({ kind: 'project', id: F.beta })
  w().setPane(F.beta, 'agents')
  useAgentic.getState().go(F.beta, { type: 'pipeline', id: F.pipeline, run: F.run, node: F.node })
  await until('beta: the pipeline page', () => q('[data-testid="pipeline-page"]')?.dataset.pipeline === F.pipeline)
  dom.beta = { pipelinePage: q('[data-testid="pipeline-page"]')?.dataset.pipeline ?? null }

  // gamma: its open Session.
  select({ kind: 'project', id: F.gamma })
  await w().loadSessions(F.gamma)
  w().openSession(F.gamma, F.session)
  await until('gamma: the Session', () => !!q('[data-testid="session-status"]'))
  dom.gamma = { sessionShown: !!q('[data-testid="session-status"]') }

  // The bot, last: its older chat (at the bottom), Settings on Terminal, sidebar 2 at 360 px.
  select({ kind: 'bot', id: F.bot })
  w().setPane(BOT_PLACE, 'chat')
  await until('the bot chat list', () => !!useChats.getState().indexes[BOT_PLACE]?.loaded)
  await useChats.getState().openChat(BOT_PLACE, F.chat)
  await until('the bot chat at the bottom', chatAtBottom)
  useApp.getState().updateSettings({ sidebar2Width: 360 })
  useApp.getState().setSettingsOpen(true)
  useApp.getState().setSettingsSection('terminal')
  await until('Settings on Terminal', () => settingsSectionShown() === L.terminal)
  await until('sidebar 2 at 360 px', () => sidebarPx() === 360)
}

/** The width sidebar 2 is drawn at (its `data-width`: with the window hidden, the CSS transition
 *  towards a new width does not run, so the box is not measured). */
const sidebarPx = () => Number(q('[data-testid="sidebar2"]')?.dataset.width ?? 0)

/** Opens every place again (a place restores when it is opened) and waits until each holds. */
async function revisit(dom: Record<string, unknown>) {
  select({ kind: 'project', id: F.alfa })
  await until('alfa restored', () => (useFiles.getState().layouts[F.alfa]?.panes.length ?? 0) === 2 && noteInView(F.note))
  dom.alfa = { noteInView: noteInView(F.note) }
  select({ kind: 'project', id: F.beta })
  await until('beta restored', () => q('[data-testid="pipeline-page"]')?.dataset.pipeline === F.pipeline && useAgentic.getState().page[F.beta]?.type === 'pipeline')
  dom.beta = { pipelinePage: q('[data-testid="pipeline-page"]')?.dataset.pipeline ?? null }
  select({ kind: 'project', id: F.gamma })
  await until('gamma restored', () => !!q('[data-testid="session-status"]'))
  dom.gamma = { sessionShown: !!q('[data-testid="session-status"]') }
  select({ kind: 'bot', id: F.bot })
  await until('the bot chat at the bottom again', chatAtBottom)
}

export async function runResumeAllSmoke(api: IpcClient, _boot: BootInfo) {
  const phase = await api.smokeResumePhase().catch(() => 0)
  const report: Record<string, unknown> = { phase }
  try {
    if (phase === 1) {
      const dom: Record<string, unknown> = {}
      await setUp(api, dom)
      dom.bot = { chatAtBottom: chatAtBottom() }
      dom.settings = settingsSectionShown()
      dom.sidebar2Px = sidebarPx()
      report.ui = { ...storeSnapshot(), dom }
    } else if (phase === 2) {
      const dom: Record<string, unknown> = {}
      // The last place first: the bot on its chat, at the bottom; Settings already open.
      await until('the bot chat at the bottom', () => useApp.getState().selection.kind === 'bot' && useChats.getState().current[BOT_PLACE] === F.chat && chatAtBottom())
      await until('Settings on Terminal', () => settingsSectionShown() === L.terminal)
      await revisit(dom)
      dom.bot = { chatAtBottom: chatAtBottom() }
      dom.settings = settingsSectionShown()
      dom.sidebar2Px = sidebarPx()
      await useWork.getState().loadTerminals(F.alfa)
      const terms = useWork.getState().terminals[F.alfa] ?? []
      report.ui = { ...storeSnapshot(), dom }
      report.location = { pausedRestart: terms.filter((t) => pausedLabel(t) === L.pausedRestart).length, terminals: terms.length }
    } else if (phase === 3) {
      await until('the bot', () => useApp.getState().selection.kind === 'bot')
      select({ kind: 'project', id: F.alfa })
    } else if (phase === 4) {
      const sel = useApp.getState().selection
      report.location = { kind: sel.kind, id: 'id' in sel ? sel.id : null }
    } else throw new Error(`unknown phase ${phase}`)
    await flushStateSync()
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeResumeReport(report).catch(() => undefined)
}
