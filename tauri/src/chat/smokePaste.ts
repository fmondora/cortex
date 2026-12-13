// CORTEX_SMOKE=chat-paste-files (T32a, debug only), prepared by `scripts/smoke-t32a.sh`: one /tmp area, a png
// and a PDF made in /tmp by the script, the fake Claude's `attachments` scenario (it «reads» every path of the
// prompt's «Attached files» block, as Read would, and logs each SHA-256), and a PRIVATE named pasteboard
// (`CORTEX_PASTEBOARD_NAME`): Rust puts the two files on it as file URLs; the general pasteboard is never
// written.
// In an area chat, then in a new Claude Code bot's chat: a paste event on the composer's field, shaped as
// WebKit gives a Finder copy (types «Files», the icon as an image, the names as text): the composer asks Rust,
// which reads the private pasteboard; two chips show (no icon chip, no text inserted, no error), a line of
// text and the composer's Send; the turn finishes. Rust compares the fake's log with the sources and the
// copies, checks the general pasteboard's change count, prints the line and exits.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { useBots } from '../state/bots'
import { useChats } from '../state/chats'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

/** Waits for `cond`, rechecking on every DOM or store change (timers are slow with the window hidden). */
function until(what: string, cond: () => boolean, ms = 20_000): Promise<void> {
  if (cond()) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const done = (err?: Error) => {
      obs.disconnect()
      offs.forEach((f) => f())
      clearInterval(iv)
      clearTimeout(to)
      if (err) reject(err)
      else resolve()
    }
    const check = () => cond() && done()
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true })
    const offs = [useChats.subscribe(check), useBots.subscribe(check), useApp.subscribe(check)]
    const iv = setInterval(check, 10)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

const chips = () => [...document.querySelectorAll<HTMLElement>('[data-testid="attachment-chip"]')]

/** A paste event as WebKit fires it for a Finder copy of files: «Files», the icon image and the names. */
function pasteLikeFinder(field: HTMLTextAreaElement, names: string[]) {
  const dt = new DataTransfer()
  dt.items.add(new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])], 'image.png', { type: 'image/png' }))
  dt.setData('text/plain', names.join('\r'))
  const ev = new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true })
  if (!ev.clipboardData?.types.includes('Files')) throw new Error('this web view builds no paste event with files')
  field.focus()
  field.dispatchEvent(ev)
  if (!ev.defaultPrevented) throw new Error('the composer did not take the paste')
}

/** One chat: the files pasted, a line of text, Send (the composer's button), the answer. Returns the chips. */
async function pasteAndSend(place: string, chatId: string, names: string[]): Promise<number> {
  await until(`the composer of ${place}`, () => !!document.querySelector('[data-testid="attach-button"]:not([disabled])'))
  const field = document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')
  if (!field) throw new Error('no composer field')
  pasteLikeFinder(field, names)
  await until(`two chips in ${place}`, () => chips().length === 2 || !!useChats.getState().attachErrors[chatId])
  const err = useChats.getState().attachErrors[chatId]
  if (err) throw new Error(`paste refused: ${err}`)
  const shown = chips().map((c) => c.querySelector('span.truncate')?.textContent ?? '')
  if (shown.join('|') !== names.join('|')) throw new Error(`chips: ${shown.join(', ')}`)
  if (field.value !== '') throw new Error('the paste inserted text')
  const n = chips().length
  useChats.getState().setDraft(chatId, 'What is in these files?')
  await until('Send enabled', () => !!document.querySelector<HTMLButtonElement>('button[aria-label="Send"]:not([disabled])'))
  document.querySelector<HTMLButtonElement>('button[aria-label="Send"]')!.click()
  await until(`the answer in ${place}`, () => {
    const s = useChats.getState()
    const last = s.convs[chatId]?.messages.at(-1)
    return !s.turns[chatId] && last?.role === 'assistant' && /^Read \d+ of \d+ attached files\.$/.test(last.text)
  }, 30_000)
  const answer = useChats.getState().convs[chatId]?.messages.at(-1)?.text ?? ''
  if (answer !== 'Read 2 of 2 attached files.') throw new Error(`answer in ${place}: ${answer}`)
  if (chips().length !== 0) throw new Error('chips left after Send')
  return n
}

export async function runPasteSmoke(api: IpcClient, boot: BootInfo) {
  const project = boot.projects.projects.find((p) => !p.missing)
  const report: Record<string, unknown> = {}
  try {
    if (!project) throw new Error('no area')
    const pid = project.id
    useChats.getState().setApi(api)
    useBots.getState().setApi(api)
    const files = await api.smokePastePrepare()
    if (files.length !== 2) throw new Error(`fixture files: ${files.length}`)
    const names = files.map((f) => f.split('/').pop() ?? f)
    let pasted = 0

    // The area chat.
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'chat')
    const areaChat = await useChats.getState().newChat(pid)
    if (!areaChat) throw new Error('no area chat')
    pasted += await pasteAndSend(pid, areaChat, names)
    // A Claude Code bot and its chat (the private pasteboard still holds the two files).
    const tpl = (await api.botTemplates())[0]
    if (!tpl) throw new Error('no bot template')
    const bot = await api.createBot({ ...tpl.draft, name: 'Paste reader', agent: { provider: 'claude', model: null }, enabledProjects: [pid], triggers: { ...tpl.draft.triggers, schedules: [] } })
    await useBots.getState().refresh()
    const place = `bot:${bot.config.id}`
    useApp.getState().select({ kind: 'bot', id: bot.config.id })
    useWork.getState().setPane(place, 'chat')
    const botChat = await useChats.getState().newChat(place)
    if (!botChat) throw new Error('no bot chat')
    pasted += await pasteAndSend(place, botChat, names)
    report.pasted = pasted
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokePasteReport(report)
}
