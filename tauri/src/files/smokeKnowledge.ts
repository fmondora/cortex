// CORTEX_SMOKE=knowledge-sources (T18a, debug only): the data folder in /tmp prepared by
// `scripts/smoke-t18a.sh` (an area with notes and a `.mcp.json` pointing at a fake MCP server, a bot
// enabled on it with SOUL and MEMORY, a chat and a Session). The Knowledge pane of the area: the four
// source groups and their counts; then a memory, the chat and the Session opened in tabs, each
// read-only (badge, no editor, nothing editable). The MCP server is never tested here: the script
// checks it was not started.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { tabKind } from './tabs'
import { modKeyInit } from '../ui/platform'

const q = (sel: string, root: ParentNode = document) => root.querySelector<HTMLElement>(sel)
const column = () => q('[data-testid="knowledge-sources"]')
const group = (id: string) => q(`[data-testid="source-group"][data-group="${id}"]`, column() ?? document)
const count = (id: string) => {
  const t = group(id)?.querySelector('[data-testid="group-count"]')?.textContent ?? ''
  return /^\d+$/.test(t) ? Number(t) : null
}

/** Waits for `cond`, rechecking on every DOM change (timers are slow with the window hidden). */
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
    const check = () => cond() && done()
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true })
    const iv = setInterval(check, 20)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

/** Opens the first item of a group and checks its tab is read-only. */
async function openReadOnly(groupId: string, kind: string): Promise<boolean> {
  const row = group(groupId)?.querySelector<HTMLElement>(`[data-testid="knowledge-item"][data-ref^="${kind}:"]`)
  if (!row) throw new Error(`no ${kind} in ${groupId}`)
  const ref = row.dataset.ref
  row.dispatchEvent(new MouseEvent('click', { bubbles: true, ...modKeyInit() }))
  await until(`${kind} open`, () => q('[data-testid="item-view"]')?.dataset.ref === ref && !!q('[data-testid="item-text"]')?.textContent?.trim())
  const view = q('[data-testid="item-view"]')!
  return !!q('[data-testid="read-only-badge"]', view) && !view.querySelector('[contenteditable="true"], textarea, input') && !q('[data-testid="note-editor"]')
}

export async function runKnowledgeSmoke(api: IpcClient, boot: BootInfo) {
  const report: Record<string, unknown> = {}
  try {
    const project = boot.projects.projects.find((p) => !p.missing)
    if (!project) throw new Error('no area')
    const pid = project.id
    useFiles.getState().setApi(api)
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'files')
    await until('the source groups', () => ['notes', 'mcp', 'memories', 'history'].every((g) => count(g) !== null))
    report.groups = column()?.querySelectorAll('[data-testid="source-group"]').length ?? 0
    report.notes = count('notes')
    report.mcp = count('mcp')
    report.memories = count('memories')
    report.history = count('history')
    const memory = await openReadOnly('memories', 'memory')
    const chat = await openReadOnly('history', 'chat')
    const session = await openReadOnly('history', 'session')
    const kinds = useFiles.getState().tabs[pid]?.items.map((t) => tabKind(t)) ?? []
    report.readOnlyTabs = memory && chat && session && JSON.stringify(kinds) === JSON.stringify(['memory', 'chat', 'session'])
    if (!report.readOnlyTabs) report.seen = kinds
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeKnowledgeReport(report).catch(() => undefined)
}
