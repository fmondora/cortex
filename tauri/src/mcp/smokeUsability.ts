// CORTEX_SMOKE=mcp-ask-usability (T21d, debug only): the data folder in /tmp prepared by
// `scripts/smoke-t21d.sh` (an area with a markdown note full of markup, a note being read, an area whose
// folder is missing, a fake stdio MCP server in /tmp, the file secret backend in /tmp, the fake Claude).
// Through the live UI: the empty MCP group says user words; with a note open, «Add MCP»: the missing
// area is disabled with «Folder not found»; name, command, a secret; «Test connection» in the sheet
// (connected) before saving; Save: the note stays, the entry opens in a new tab with «Added in
// Cortex.». Then a search: the note's hit reads title first, the path as secondary text, a plain-text
// snippet with the match highlighted. Then Ask: the field's placeholder, one question, its title in the
// header, «Earlier questions» and the Knowledge history. Rust rechecks the registry and looks for the
// secret on disk (`smoke_usability_report`); the script looks everywhere else.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { openInPane } from '../files/FilesPane'
import { openKnowledgeSearch } from '../files/KnowledgeSearch'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useMcp } from '../state/mcp'
import { useSearch } from '../state/search'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P } from '../ui/labels'

/** The fake MCP server and the notes the script writes. */
const SERVER = '/tmp/cortex-tauri-t21d-mcp.py'
const READING = 'notes/reading.md'
const ROADMAP = 'notes/roadmap.md'
export const USABILITY_QUESTION = 'Where is the quasar parser? [scenario:ask]'
/** Words that name a file, a store or a format. */
const TECH = /\.json|Keychain|secret store|registry|\.mcp\b/i

const q = (sel: string, root: ParentNode = document) => root.querySelector<HTMLElement>(sel)

/** Waits for `cond`, rechecking on every DOM change and every 20 ms (timers are slow when hidden). */
function until(what: string, cond: () => boolean, ms = 25_000): Promise<void> {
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

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))

/** Types into a React-controlled field as a user would. */
function type(el: HTMLInputElement | HTMLTextAreaElement, text: string) {
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype
  Object.getOwnPropertyDescriptor(proto, 'value')?.set?.call(el, text)
  el.dispatchEvent(new Event('input', { bubbles: true }))
}

const byLabel = <T extends HTMLElement>(root: ParentNode, label: string) => [...root.querySelectorAll<T>('[aria-label]')].find((e) => e.getAttribute('aria-label') === label) ?? null
const button = (root: ParentNode, text: string | RegExp) => [...root.querySelectorAll<HTMLButtonElement>('button')].find((b) => (typeof text === 'string' ? b.textContent?.trim() === text : text.test(b.textContent ?? ''))) ?? null

/** The DOM without the password fields' own values. */
function domOutsideField() {
  const c = document.body.cloneNode(true) as HTMLElement
  c.querySelectorAll('input[type="password"]').forEach((i) => i.removeAttribute('value'))
  return c.innerHTML
}

export async function runUsabilitySmoke(api: IpcClient, boot: BootInfo) {
  const report: Record<string, unknown> = {}
  const steps: string[] = []
  report.steps = steps
  try {
    const area = boot.projects.projects.find((p) => !p.missing)
    const gone = boot.projects.projects.find((p) => p.missing)
    if (!area || !gone) throw new Error('an area and a missing area are needed')
    const pid = area.id
    report.missingAreaId = gone.id
    useFiles.getState().setApi(api)
    useMcp.getState().setApi(api)
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'files')

    // B6: the empty MCP group in user words.
    const group = () => q('[data-testid="knowledge-sources"] [data-testid="source-group"][data-group="mcp"]')
    await until('the MCP group', () => /^\d+$/.test(group()?.querySelector('[data-testid="group-count"]')?.textContent ?? ''))
    const emptyText = group()!.textContent ?? ''
    const wordsEmpty = emptyText.includes(P.noMcpServers) && !TECH.test(emptyText)
    steps.push('empty group')

    // B3: a note being read (a clean preview), then Add MCP.
    openInPane(pid, READING)
    await until('the note being read', () => q('[data-testid="note-editor"]')?.dataset.path === READING)
    byLabel<HTMLButtonElement>(group()!, L.addMcp)!.click()
    await until('the sheet', () => !!q('[data-testid="add-mcp-sheet"]'))
    const sheet = q('[data-testid="add-mcp-sheet"]')!
    // B9: the missing area.
    const goneBox = byLabel<HTMLInputElement>(sheet, gone.name)
    const goneRow = goneBox?.closest('[data-testid="mcp-area"]')
    report.missingDisabled = !!goneBox && goneBox.disabled && !goneBox.checked && !!goneRow?.querySelector('[data-testid="folder-not-found"]')?.textContent?.includes(P.folderNotFound)
    steps.push('missing area')
    // The form, with a secret made here (Rust reads it back from the store to look for leaks).
    const secret = `local-${crypto.randomUUID()}`
    type(byLabel<HTMLInputElement>(sheet, L.name)!, 'fake-docs')
    type(byLabel<HTMLInputElement>(sheet, L.command)!, '/usr/bin/python3')
    type(byLabel<HTMLTextAreaElement>(sheet, L.arguments)!, `-I\n${SERVER}`)
    button(sheet, new RegExp(L.addRow))!.click()
    await until('a variable row', () => !!byLabel(sheet, 'Variable 1'))
    type(byLabel<HTMLInputElement>(sheet, 'Variable 1')!, 'API_KEY')
    byLabel<HTMLInputElement>(sheet, 'Secret 1')!.click()
    await until('the secret field', () => byLabel<HTMLInputElement>(sheet, 'Value 1')?.type === 'password')
    type(byLabel<HTMLInputElement>(sheet, 'Value 1')!, secret)
    await sleep(30)
    // Test connection before saving.
    button(sheet, new RegExp(L.testConnection))!.click()
    await until('the test result', () => !!q('[data-testid="mcp-draft-result"]', sheet))
    const result = q('[data-testid="mcp-draft-result"]', sheet)!
    report.testResult = result.textContent
    const secretShown = domOutsideField().includes(secret) || (document.body.textContent ?? '').includes(secret)
    report.testedBeforeSave = result.dataset.ok === 'true' && !secretShown
    if (secretShown) throw new Error('the secret is in the DOM')
    steps.push('tested')
    const wordsSheet = !TECH.test(sheet.textContent ?? '')
    // Save: the note stays, the entry opens in a new tab next to it.
    button(sheet, L.save)!.click()
    await until('the sheet to close', () => !q('[data-testid="add-mcp-sheet"]'))
    await until('the entry tab', () => (useFiles.getState().tabs[pid]?.items ?? []).some((t) => t.item?.kind === 'mcp'))
    const strip = useFiles.getState().tabs[pid]!
    const active = strip.items[strip.active]
    report.tabs = strip.items.map((t) => t.path ?? t.item?.kind ?? 'new')
    report.noteKept = strip.items.some((t) => t.path === READING) && active?.item?.kind === 'mcp'
    report.entryId = active?.item?.ref.replace(/^mcp:/, '') ?? ''
    await until('the entry view', () => !!q('[data-testid="item-view"] [data-testid="mcp-source-note"]'))
    const note = q('[data-testid="mcp-source-note"]')!
    const view = q('[data-testid="item-view"]')!
    const wordsEntry = note.textContent?.trim() === P.mcpAddedSource && note.title === P.mcpAddedDetail && !TECH.test(view.textContent ?? '')
    if ((document.body.textContent ?? '').includes(secret) || domOutsideField().includes(secret)) throw new Error('the secret is in the DOM after saving')
    steps.push('saved')

    // B5: search. The index starts at launch: wait for the note in it, then search through the UI.
    const end = Date.now() + 25_000
    for (;;) {
      const r = await api.searchKnowledge({ query: 'quasar', areas: [pid] }).catch(() => null)
      if (r?.hits.some((h) => h.ref === `file:${ROADMAP}`)) break
      if (Date.now() > end) throw new Error('the note is not in the index')
      await sleep(200)
    }
    openKnowledgeSearch(pid, 'quasar')
    const hit = () => q(`[data-testid="knowledge-search"] [data-testid="search-hit"][data-ref="file:${ROADMAP}"]`)
    await until('the search hit', () => !!hit())
    const title = hit()!.querySelector('[data-testid="search-hit-title"]')?.textContent ?? ''
    const where = hit()!.querySelector('[data-testid="search-hit-where"]')?.textContent ?? ''
    const snippet = hit()!.querySelector('[data-testid="search-snippet"]')
    const text = snippet?.textContent ?? ''
    report.hitTitle = title
    report.hitWhere = where
    report.snippet = text
    report.titleFirst = title === 'Roadmap' && where === ROADMAP
    report.plainSnippet =
      text.length > 0 &&
      !/\*\*|```|~~~|\]\(|\[\[|\]\]|^---|tags:|title:|https?:/.test(text) &&
      snippet?.querySelector('mark')?.textContent?.toLowerCase() === 'quasar' &&
      // Whole words at a cut: «…» then a word start; never «…» glued inside a word at the end.
      (!text.startsWith('…') || /^…[\p{Lu}\p{Ll}\p{N}]/u.test(text)) &&
      (!text.endsWith('…') || /[\p{L}\p{N}.!?;:)]…$/u.test(text))
    useSearch.getState().hide()
    await until('the search to close', () => !q('[data-testid="knowledge-search"]'))
    steps.push('searched')

    // B4: Ask, its placeholder, one question, its title in three places.
    q('[data-testid="ask-open"]')!.click()
    await until('the Ask tab', () => !!q('[data-testid="ask-view"] textarea'))
    const box = q('[data-testid="ask-view"] textarea') as HTMLTextAreaElement
    report.askPlaceholder = box.placeholder === P.askPlaceholder
    type(box, USABILITY_QUESTION)
    await sleep(50)
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    const askChat = () => q('[data-testid="ask-view"]')?.dataset.chat ?? ''
    await until('the Ask chat', () => !!askChat())
    await until('the answer', () => !useChats.getState().turns[askChat()] && document.querySelectorAll('[data-testid="ask-view"] [data-testid="citation"]').length > 0)
    const header = () => q('[data-testid="ask-view"] header [data-verbatim]')?.textContent ?? ''
    const option = () => [...document.querySelectorAll<HTMLOptionElement>('[data-testid="ask-view"] select option')].some((o) => o.textContent === USABILITY_QUESTION)
    const history = () => q('[data-testid="knowledge-sources"] [data-testid="source-group"][data-group="history"]')?.textContent?.includes(USABILITY_QUESTION) ?? false
    await until('the title in the history', () => header() === USABILITY_QUESTION && option() && history(), 15_000).catch(() => undefined)
    report.titles = { header: header(), option: option(), history: history() }
    report.askTitled = [header() === USABILITY_QUESTION, option(), history()].filter(Boolean).length
    const wordsAsk = !TECH.test(q('[data-testid="ask-view"]')?.textContent ?? '')
    steps.push('asked')

    report.userWords = wordsEmpty && wordsSheet && wordsEntry && wordsAsk
    report.words = { wordsEmpty, wordsSheet, wordsEntry, wordsAsk }
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeUsabilityReport(report).catch(() => undefined)
}
