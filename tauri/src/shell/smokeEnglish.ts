// CORTEX_SMOKE=english (T13a, debug only): in the hidden test window, with the data prepared by
// `scripts/smoke-t13a.sh` in /tmp (two projects, one with a missing folder, and the fake Claude),
// it walks the screens and looks for Italian in everything on screen (`ui/italian.ts`): project rail,
// empty chat, a new chat, terminal, files, agent map, marketplace, new Session, Attention, Running,
// All bots, the New bot sheet, every Settings tab, a project with a missing folder and an error from
// Rust. The data shown (project names and paths) is the only allowlist. Then it asks Rust
// (`smoke_english_report`) to print the line and quit.
// T17: the same walk with CORTEX_SMOKE=areas looks for the old name «Project» instead
// (`ui/areaWords.ts`); CORTEX_SMOKE=areas-plant plants one on every screen, to prove the check bites.
// T18d: the `areas` walk also reports a section named «Files» (`filesSections`); the plant adds a «Files»
// tab too. T21c: sidebar 2 has no tabs and follows the pane: each pane screen also waits for sidebar 2's
// matching section (chats, Sessions and terminals, source groups, agentic map), so its text is checked.

import type { IpcClient } from '../ipc/client'
import type { Project } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { filesSections, projectStrings, saysProject } from '../ui/areaWords'
import { italianStrings, looksItalian } from '../ui/italian'
import { L } from '../ui/labels'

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
/** T21c: sidebar 2 shows the section of the pane on screen. */
const beside = (section: string) => q('[data-testid="sidebar2-content"]')?.dataset.section === section
const settle = () => new Promise((r) => setTimeout(r, 150))

export type WalkMode = 'english' | 'areas' | 'areas-plant'

export async function runEnglishSmoke(api: IpcClient, projects: Project[], mode: WalkMode = 'english') {
  const english = mode === 'english'
  const strings = english ? italianStrings : projectStrings
  const why1 = english ? looksItalian : saysProject
  if (mode === 'areas-plant') {
    const plant = document.createElement('span')
    plant.dataset.t17Plant = ''
    plant.textContent = ['Pro', 'ject bar'].join('')
    document.body.append(plant)
    const tab = document.createElement('div')
    tab.setAttribute('role', 'tab')
    tab.dataset.t18dPlant = ''
    tab.textContent = 'Files'
    document.body.append(tab)
  }
  const seen: string[] = []
  const missing: string[] = []
  const found: { screen: string; text: string; why: string }[] = []
  const allowed = projects.flatMap((p) => [p.name, p.rootPath])
  // A screen: wait for its mark, give it a moment to load, then look for Italian.
  const screen = async (name: string, ready: () => boolean) => {
    if (!(await until(ready))) {
      missing.push(name)
      return
    }
    await settle()
    seen.push(name)
    for (const f of strings(document.body, allowed)) found.push({ screen: name, ...f })
    if (!english) for (const f of filesSections(document.body)) found.push({ screen: name, ...f })
  }
  let error: string | undefined
  try {
    const project = projects.find((p) => !p.missing)
    const gone = projects.find((p) => p.missing)
    if (!project || !gone) throw new Error('the smoke projects are missing')
    const pid = project.id
    const select = (s: Parameters<ReturnType<typeof useApp.getState>['select']>[0]) => useApp.getState().select(s)

    select({ kind: 'project', id: pid })
    await screen('projects · empty chat', () => q('main h1')?.textContent === L.noChat && beside('chat'))

    useChats.getState().setApi(api)
    const chatId = await useChats.getState().newChat(pid)
    await screen('chat', () => !!chatId && !!q('textarea[aria-label]'))

    useWork.getState().setPane(pid, 'terminal')
    await screen('terminal', () => (q('main')?.textContent ?? '').includes('No terminals open') && beside('work'))

    useWork.getState().setPane(pid, 'files')
    // T19a: typed tabs come back after a restart (the second walk starts on the first one's Ask tab):
    // a new tab shows the browser.
    useFiles.getState().newTab(pid)
    await screen('files', () => !!q('[data-testid=files-browser]') && beside('files'))

    // T18d: Knowledge › Ask (a tab of the Knowledge pane).
    useFiles.getState().openItem(pid, { kind: 'ask', ref: `ask:${pid}`, title: L.ask }, { newTab: true })
    await screen('knowledge · ask', () => !!q('[data-testid=ask-view]'))

    useWork.getState().setPane(pid, 'agents')
    useAgentic.getState().go(pid, { type: 'map' })
    await screen('agents · map', () => (!!q('[data-testid=agentic-map]') || !!q('[data-testid=agentic-empty]')) && beside('agents'))
    useAgentic.getState().go(pid, { type: 'market' })
    await screen('agents · marketplace', () => !!q('[data-testid=marketplace]'))

    useWork.setState({ currentSession: { ...useWork.getState().currentSession, [pid]: null } })
    useWork.getState().setPane(pid, 'session')
    await screen('new Session', () => q('main h1')?.textContent === L.newSession && beside('work'))

    select({ kind: 'attention' })
    await screen('attention', () => !!q('main h1'))
    select({ kind: 'running' })
    await screen('running', () => !!q('main h1'))
    select({ kind: 'bots' })
    await screen('all bots', () => (q('main h1')?.textContent ?? '').startsWith(L.allBots))
    q(`button[aria-label="${L.newBot}"]`)?.click()
    await screen('new bot', () => !!q(`[role=dialog][aria-label="${L.newBot}"]`))
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await until(() => !q(`[role=dialog][aria-label="${L.newBot}"]`), 3000)

    useApp.getState().setSettingsOpen(true)
    for (const tab of [L.appearance, L.chat, L.terminal, L.agents, L.data]) {
      await until(() => !!q('[role=dialog] [role=tab]'))
      const button = [...document.querySelectorAll<HTMLElement>('[role=dialog] [role=tab]')].find((t) => t.textContent === tab)
      button?.click()
      await screen(`settings · ${tab}`, () => button?.getAttribute('aria-selected') === 'true')
    }
    useApp.getState().setSettingsOpen(false)

    // A project whose folder is gone, and an error that comes from Rust.
    select({ kind: 'project', id: gone.id })
    await screen('missing folder', () => !!q('main'))
    const rustError = await api.renameProject('00000000-0000-4000-8000-000000000000', 'x').then(
      () => null,
      (e: { message?: string }) => e?.message ?? String(e),
    )
    seen.push('error from Rust')
    const why = rustError ? why1(rustError) : 'no error'
    if (why) found.push({ screen: 'error from Rust', text: rustError ?? '', why })
  } catch (e) {
    error = e instanceof Error ? e.message : String(e)
  }
  await api.smokeEnglishReport({ screens: seen.length, seen, missing, found, ...(error ? { error } : {}) })
}
