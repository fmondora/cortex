// CORTEX_SMOKE=knowledge-search (T18c, debug only): the data folder in /tmp prepared by
// `scripts/smoke-t18c.sh` (two areas with the same word in notes, bot memories, chats and Sessions).
// Through the UI: the area's Knowledge pane, ⇧⌘F, the word typed, the results grouped by source with
// each kind present and none from the other area, Return opens the first one at its match. Then the
// index file is deleted under the running app and the same search finds everything again. Rust
// rechecks it all (`smoke_search_report`).

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { modKeyInit } from '../ui/platform'

export const SMOKE_QUERY = 'quasar'

const q = (sel: string, root: ParentNode = document) => root.querySelector<HTMLElement>(sel)

/** Waits for `cond`, rechecking on every DOM change and every 20 ms. */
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

async function untilAsync(what: string, cond: () => Promise<boolean>, ms = 20_000) {
  const end = Date.now() + ms
  while (Date.now() < end) {
    if (await cond().catch(() => false)) return
    await new Promise((r) => setTimeout(r, 50))
  }
  throw new Error(`waiting for ${what}`)
}

/** Types into a React-controlled input as a user would. */
function type(input: HTMLInputElement, text: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set
  setter?.call(input, text)
  input.dispatchEvent(new Event('input', { bubbles: true }))
}

export async function runSearchSmoke(api: IpcClient, boot: BootInfo) {
  const report: Record<string, unknown> = { query: SMOKE_QUERY }
  try {
    const projects = boot.projects.projects.filter((p) => !p.missing)
    const area = projects.find((p) => p.name === 'search') ?? projects[0]
    const other = projects.find((p) => p.id !== area?.id)
    if (!area || !other) throw new Error('two areas are needed')
    report.areaId = area.id
    report.otherAreaId = other.id
    useFiles.getState().setApi(api)
    useApp.getState().select({ kind: 'project', id: area.id })
    useWork.getState().setPane(area.id, 'files')
    await until('the Knowledge pane', () => !!q('[data-testid="knowledge-search-field"]'))
    await untilAsync('the index', async () => (await api.knowledgeIndexStatus()).state === 'ready')

    // ⇧⌘F opens the search on the selected area.
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', code: 'KeyF', ...modKeyInit(), shiftKey: true, bubbles: true }))
    await until('the search panel', () => !!q('[data-testid="knowledge-search"]'))
    const area_select = q('[data-testid="knowledge-search"] select') as HTMLSelectElement | null
    if (area_select?.value !== area.id) throw new Error(`the search is not on the area (${area_select?.value})`)
    const input = q('[data-testid="knowledge-search"] input[role="combobox"]') as HTMLInputElement
    type(input, SMOKE_QUERY)
    await until('grouped results', () => document.querySelectorAll('[data-testid="search-group"]').length === 3)
    const rows = [...document.querySelectorAll<HTMLElement>('[data-testid="search-hit"]')]
    const kinds = (k: string[]) => rows.filter((r) => k.includes(r.dataset.kind ?? '')).length
    report.hits = { notes: kinds(['note', 'file']), memories: kinds(['memory']), chats: kinds(['chat']), sessions: kinds(['session']) }
    report.uiOtherAreaHits = rows.filter((r) => (r.dataset.area ?? '').toUpperCase() !== area.id.toUpperCase()).length
    if (!rows.every((r) => r.querySelector('[data-testid="search-snippet"] mark'))) throw new Error('a result without its highlighted match')

    // Return opens the first result (a note or a file) in a Knowledge tab, with the cursor on the match.
    const first = rows[0]?.dataset.ref ?? ''
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    const editorPath = () => q('[data-testid="note-editor"], [data-testid="code-view"]')?.dataset.path
    await until('the result open', () => !q('[data-testid="knowledge-search"]') && (editorPath() === first.replace(/^file:/, '') || q('[data-testid="item-view"]')?.dataset.ref === first))
    const tab = useFiles.getState().tabs[area.id]
    report.opened = !!tab && tab.items.some((t) => (t.path && `file:${t.path}` === first) || t.item?.ref === first)
    if (first.startsWith('file:')) {
      await until('the cursor on the match', () => (q('[data-testid="note-editor"], [data-testid="code-view"]')?.dataset.jumped ?? '').toLowerCase() === SMOKE_QUERY)
    }

    // The index file deleted under the running app: the same search finds everything again.
    await api.smokeSearchDropIndex()
    await untilAsync('the rebuilt index', async () => {
      const r = await api.searchKnowledge({ query: SMOKE_QUERY, areas: [area.id] })
      return r.status.state === 'ready' && new Set(r.hits.map((h) => h.kind)).size >= 4
    })
    report.rebuilt = true
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeSearchReport(report).catch(() => undefined)
}
