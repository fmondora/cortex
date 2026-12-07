// CORTEX_SMOKE=knowledge-ask (T18d, debug only): the data folder in /tmp prepared by
// `scripts/smoke-t18d.sh` (two areas with the same word, a bot enabled on one of them only).
// Through the UI: the area's Knowledge pane, «Ask», a question; the fake Claude (scenario `ask`) calls
// `cortex_search` then `cortex_read` through the app's relay and answers with two citations; a click
// on the first opens the cited item at the cited lines. Then a bot turn (`run_bot_now`, the fake in
// scenario `bot_mcp`) calls `cortex_search` on its enabled area and on the other one. Rust rechecks
// it all from the call log (`smoke_ask_report`).

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { parseCite } from './cite'
import { useChats } from '../state/chats'
import { useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

export const SMOKE_QUESTION = 'What do we know about the quasar parser? [scenario:ask]'

const q = (sel: string, root: ParentNode = document) => root.querySelector<HTMLElement>(sel)

/** Waits for `cond`, rechecking on every DOM change and every 20 ms. */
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

async function untilAsync(what: string, cond: () => Promise<boolean>, ms = 25_000) {
  const end = Date.now() + ms
  while (Date.now() < end) {
    if (await cond().catch(() => false)) return
    await new Promise((r) => setTimeout(r, 100))
  }
  throw new Error(`waiting for ${what}`)
}

/** Types into a React-controlled textarea as a user would. */
function type(box: HTMLTextAreaElement, text: string) {
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')?.set?.call(box, text)
  box.dispatchEvent(new Event('input', { bubbles: true }))
}

export async function runAskSmoke(api: IpcClient, boot: BootInfo) {
  const report: Record<string, unknown> = {}
  try {
    const projects = boot.projects.projects.filter((p) => !p.missing)
    const area = projects.find((p) => p.name === 'ask') ?? projects[0]
    const other = projects.find((p) => p.id !== area?.id)
    if (!area || !other) throw new Error('two areas are needed')
    report.areaId = area.id
    report.otherAreaId = other.id
    useFiles.getState().setApi(api)
    useApp.getState().select({ kind: 'project', id: area.id })
    useWork.getState().setPane(area.id, 'files')

    // Knowledge › Ask, the question, the answer with its citations.
    await until('the Ask button', () => !!q('[data-testid="ask-open"]'))
    q('[data-testid="ask-open"]')!.click()
    await until('the Ask tab', () => !!q('[data-testid="ask-view"] textarea'))
    const box = q('[data-testid="ask-view"] textarea') as HTMLTextAreaElement
    type(box, SMOKE_QUESTION)
    await new Promise((r) => setTimeout(r, 50))
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    const askChat = () => q('[data-testid="ask-view"]')?.dataset.chat ?? ''
    await until('the Ask chat', () => !!askChat())
    await until('the answer', () => {
      const id = askChat()
      return !useChats.getState().turns[id] && document.querySelectorAll('[data-testid="ask-view"] [data-testid="citation"]').length > 0
    })
    const buttons = [...document.querySelectorAll<HTMLElement>('[data-testid="ask-view"] [data-testid="citation"]')]
    const cites = [...new Set(buttons.map((b) => b.dataset.cite ?? ''))]
    report.cites = cites
    report.citations = cites.length
    report.askChatId = askChat()
    report.askHidden = !(useChats.getState().indexes[area.id]?.chats ?? []).some((c) => c.id === askChat())

    // The first citation opens its item, in a new tab, at the cited lines.
    const first = parseCite(cites[0] ?? '')
    if (!first) throw new Error(`not a citation: ${cites[0]}`)
    buttons[0].click()
    if (first.ref.startsWith('file:')) {
      const path = first.ref.slice(5)
      await until('the cited note', () => q('[data-testid="note-editor"]')?.dataset.path === path && !!q('[data-testid="note-editor"]')?.dataset.jumped)
    } else {
      await until('the cited item', () => q('[data-testid="item-view"]')?.dataset.ref === first.ref && !!q('[data-testid="cited-lines"]'))
    }
    const tabs = useFiles.getState().tabs[area.id]?.items ?? []
    report.opened = tabs.some((t) => t.item?.kind === 'ask') && tabs.some((t) => (t.path && `file:${t.path}` === first.ref) || t.item?.ref === first.ref)

    // A bot turn: cortex_search on its enabled area and on the other one (requests in FAKE_CLAUDE_MCP).
    const bot = (await api.listBots()).bots.find((b) => b.config.enabledProjects.some((p) => p.toUpperCase() === area.id.toUpperCase()))
    if (!bot) throw new Error('no bot enabled on the area')
    report.botId = bot.config.id
    await api.runBotNow(bot.config.id)
    await untilAsync('the bot calls', async () => (await api.mcpCalls({ agentKind: 'bot' }, 50)).filter((c) => c.tool === 'cortex_search').length >= 2)
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeAskReport(report).catch(() => undefined)
}
