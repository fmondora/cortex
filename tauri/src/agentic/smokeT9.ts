// CORTEX_SMOKE=t9 (T9, debug only): in the hidden test window, with the project and the fake HOME
// prepared by `scripts/smoke-t9.sh` in /tmp (fake Claude Code plugin cache, a trap `projects` next to
// it) and the fake Claude, tries live:
//
// - noteTableLive / noteTableRead: the note with the GFM table is a <table> in Live and Reading;
// - sourcePipes: Source keeps the `|`;
// - mapAgent: the map lists the plugin's agent as «from marketplace bottega · local»;
// - noRemoteBadge: no «remote» badge in the map;
// - proposalValid / inventoryAgent / nodeOrigin: «Read with AI» (the fake's answer) uses the plugin's
//   agent, the proposal is valid, no «remote» nor «missing agent»;
// - noRepeats (T9 §3): in Chat, Files, Map, «Read with AI» and New Session no tab has the title's name
//   and no level repeats its parent (`ui/navCheck.ts`); `levels` says what was on screen;
// then asks Rust (`smoke_t9_report`) to recheck from disk and exit.

import type { IpcClient } from '../ipc/client'
import type { Project } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { navLevels, repeatedLabels } from '../ui/navCheck'
import { L } from '../ui/labels'

export const T9_NOTE = 'note/costi.md'
export const T9_AGENT = 'revisore-sicurezza'
const BADGE = 'from marketplace bottega · local'

function until(cond: () => boolean, ms = 15_000): Promise<boolean> {
  if (cond()) return Promise.resolve(true)
  return new Promise((resolve) => {
    const start = Date.now()
    const iv = setInterval(() => {
      if (cond()) {
        clearInterval(iv)
        resolve(true)
      } else if (Date.now() - start > ms) {
        clearInterval(iv)
        resolve(false)
      }
    }, 25)
  })
}

const q = (sel: string) => document.querySelector<HTMLElement>(sel)
const editor = () => q(`[data-testid="note-editor"][data-path="${T9_NOTE}"]`)
const tableOk = (root: HTMLElement | null) => {
  const t = root?.querySelector('[data-testid="md-table"] table')
  return !!t && t.querySelectorAll('thead th').length === 3 && t.querySelectorAll('tbody tr').length === 3 && t.querySelector('tbody code')?.textContent === 'build'
}

export async function runT9Smoke(api: IpcClient, projects: Project[]) {
  const report: Record<string, unknown> = {}
  const levels: Record<string, unknown> = {}
  const repeats: Record<string, string[]> = {}
  // One view: wait for its marker, then record levels and repeats.
  const view = async (name: string, ready: () => boolean) => {
    const seen = await until(ready)
    levels[name] = seen ? navLevels(document) : 'non vista'
    const r = seen ? repeatedLabels(document) : ['vista non comparsa']
    if (r.length) repeats[name] = r
  }
  const project = projects.find((p) => p.name === 'bottega')
  try {
    if (!project) throw new Error('progetto bottega mancante')
    const pid = project.id
    useApp.getState().select({ kind: 'project', id: pid })
    await view('chat', () => q('main h1')?.textContent === L.noChat)

    // 1. The note with the table, from the Files pane: Live, Reading, Source.
    report.stage = 'nota'
    const files = useFiles.getState()
    files.setApi(api)
    files.setMode('live')
    useWork.getState().setPane(pid, 'files')
    await view('file', () => !!q('[data-testid=files-browser] nav [data-crumb]'))
    await import('../files/NoteEditor')
    files.openFile(pid, T9_NOTE)
    report.noteTableLive = await until(() => tableOk(editor()))
    useFiles.getState().setMode('read')
    report.noteTableRead = await until(() => editor()?.querySelector('.cm-content')?.getAttribute('contenteditable') === 'false' && tableOk(editor()))
    useFiles.getState().setMode('source')
    report.sourcePipes = await until(() => !editor()?.querySelector('table') && (editor()?.textContent ?? '').includes('| alfa | `build` | 10 |'))
    useFiles.getState().setMode('live')

    // 2. The map: the installed plugin's agent is local, origin marketplace.
    report.stage = 'mappa'
    useWork.getState().setPane(pid, 'agents')
    useAgentic.getState().go(pid, { type: 'map' })
    report.mapAgent = await until(() => {
      const row = [...document.querySelectorAll<HTMLElement>('[data-testid=card-agents] li')].find((li) => li.textContent?.includes(T9_AGENT))
      return row?.querySelector('[data-testid=origin-badge]')?.textContent === BADGE
    })
    const badges = [...document.querySelectorAll('[data-testid=agentic-map] [data-testid=origin-badge]')].map((b) => b.textContent ?? '')
    report.badges = badges
    report.noRemoteBadge = badges.length > 0 && badges.every((b) => !b.includes('remote'))
    await view('mappa', () => !!q('[data-testid=agentic-map] h1'))

    // 3. «Read with AI»: the fake's proposal uses the plugin's agent.
    report.stage = 'leggi'
    useAgentic.getState().go(pid, { type: 'read' })
    report.proposalValid = await until(() => q('[data-testid=proposal]')?.dataset.valid === 'true', 30_000)
    const inv = q('[data-testid=inventory]')
    const item = [...(inv?.querySelectorAll<HTMLElement>('li') ?? [])].find((li) => li.textContent?.includes(T9_AGENT))
    report.inventoryAgent = item?.querySelector('[data-testid=origin-badge]')?.textContent === BADGE
    report.nodeOrigin = q('[data-testid=node-rivedi]')?.dataset.origin === BADGE
    const page = q('[data-testid=read-with-ai]')?.textContent ?? ''
    report.noRemoteText = !!page && !/remote|missing agent|not found/.test(page)
    await view('leggi', () => !!q('[data-testid=read-with-ai] h1') && !!q('main nav [data-crumb]'))

    // 4. New session: the tab is «Session», the title «New session».
    report.stage = 'sessione'
    useWork.setState({ currentSession: { ...useWork.getState().currentSession, [pid]: null } })
    useWork.getState().setPane(pid, 'session')
    await view('sessione', () => q('main h1')?.textContent === L.newSession)
    report.levels = levels
    report.repeats = repeats
    report.noRepeats = Object.keys(levels).length === 5 && Object.keys(repeats).length === 0
    report.stage = 'fine'
  } catch (e) {
    report.error = e instanceof Error ? e.message : String(e)
  }
  await api.smokeT9Report(report, project?.id ?? '')
}
