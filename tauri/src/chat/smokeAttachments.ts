// CORTEX_SMOKE=chat-attachments (T22f, debug only), prepared by `scripts/smoke-t22f.sh`: one /tmp area,
// a png and a PDF made in /tmp by the script, the fake Claude's `attachments` scenario (it «reads» every
// path of the prompt's «Attached files» block, as Read would: only inside the turn's folder or an
// --add-dir one, and logs each SHA-256).
// Launch 1: in an area chat, then in a new Claude Code bot's chat, the two files go through the store's
// `attachPaths` (what 📎 and a drop call once they have the paths: the system dialog and a native drop
// cannot be driven), show as chips, and are sent with a line of text from the composer's Send button;
// the turn finishes and the image's thumbnail shows (bytes from the local copy).
// Launch 2 (relaunch, same data): both chats again, the thumbnails back from the copies.
// Rust compares the fake's log with the sources and the copies, prints the line and exits.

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

const chips = () => document.querySelectorAll('[data-testid="attachment-chip"]').length
const thumbs = () => [...document.querySelectorAll<HTMLImageElement>('[data-testid="attachment-thumb"]')].filter((i) => i.src.startsWith('data:image/png;base64,') && i.src.length > 40).length
const fileItems = () => [...document.querySelectorAll<HTMLElement>('[data-testid="attachment"][data-kind="file"]')].length

/** One chat: the files attached, a line of text, Send (the composer's button), the answer, the thumbnail. */
async function sendIn(place: string, chatId: string, files: string[]) {
  const chats = useChats.getState()
  await until(`the composer of ${place}`, () => !!document.querySelector('[data-testid="attach-button"]:not([disabled])'))
  await chats.attachPaths(place, chatId, files)
  const err = useChats.getState().attachErrors[chatId]
  if (err) throw new Error(`attach refused: ${err}`)
  await until('two chips', () => chips() === 2)
  chats.setDraft(chatId, 'What is in these files?')
  await until('Send enabled', () => !!document.querySelector<HTMLButtonElement>('button[aria-label="Send"]:not([disabled])'))
  document.querySelector<HTMLButtonElement>('button[aria-label="Send"]')!.click()
  await until(`the answer in ${place}`, () => {
    const s = useChats.getState()
    const last = s.convs[chatId]?.messages.at(-1)
    return !s.turns[chatId] && last?.role === 'assistant' && /^Read \d+ of \d+ attached files\.$/.test(last.text)
  }, 30_000)
  const answer = useChats.getState().convs[chatId]?.messages.at(-1)?.text ?? ''
  if (answer !== 'Read 2 of 2 attached files.') throw new Error(`answer in ${place}: ${answer}`)
  if (chips() !== 0) throw new Error('chips left after Send')
  await until(`the thumbnail in ${place}`, () => thumbs() === 1 && fileItems() === 1)
}

/** Launch 2: the chat with attachments in `place` reopened, its thumbnail from the copy. */
async function reopen(place: string) {
  await useChats.getState().loadIndex(place)
  const id = useChats.getState().indexes[place]?.chats[0]?.id
  if (!id) throw new Error(`no chat in ${place}`)
  await useChats.getState().openChat(place, id)
  useWork.getState().setPane(place, 'chat')
  await until(`the thumbnail in ${place} after the relaunch`, () => thumbs() === 1 && fileItems() === 1)
}

export async function runAttachmentsSmoke(api: IpcClient, boot: BootInfo) {
  const project = boot.projects.projects.find((p) => !p.missing)
  const report: Record<string, unknown> = {}
  try {
    if (!project) throw new Error('no area')
    const pid = project.id
    const { phase, files } = await api.smokeAttachInfo()
    report.phase = phase
    if (files.length !== 2) throw new Error(`fixture files: ${files.length}`)
    useChats.getState().setApi(api)
    useBots.getState().setApi(api)

    if (phase === 1) {
      // The area chat.
      useApp.getState().select({ kind: 'project', id: pid })
      useWork.getState().setPane(pid, 'chat')
      const areaChat = await useChats.getState().newChat(pid)
      if (!areaChat) throw new Error('no area chat')
      await sendIn(pid, areaChat, files)
      report.areaChat = areaChat
      // A Claude Code bot and its chat.
      const tpl = (await api.botTemplates())[0]
      if (!tpl) throw new Error('no bot template')
      const bot = await api.createBot({ ...tpl.draft, name: 'Attachment reader', agent: { provider: 'claude', model: null }, enabledProjects: [pid], triggers: { ...tpl.draft.triggers, schedules: [] } })
      await useBots.getState().refresh()
      const place = `bot:${bot.config.id}`
      useApp.getState().select({ kind: 'bot', id: bot.config.id })
      useWork.getState().setPane(place, 'chat')
      const botChat = await useChats.getState().newChat(place)
      if (!botChat) throw new Error('no bot chat')
      await sendIn(place, botChat, files)
      report.botChat = botChat
      report.thumbnails = 2
    } else {
      useApp.getState().select({ kind: 'project', id: pid })
      await reopen(pid)
      await useBots.getState().refresh()
      const bot = useBots.getState().load?.bots.find((b) => b.config.name === 'Attachment reader')
      if (!bot) throw new Error('the bot is gone after the relaunch')
      useApp.getState().select({ kind: 'bot', id: bot.config.id })
      await reopen(`bot:${bot.config.id}`)
      report.thumbnails = 2
    }
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeAttachReport(report)
}
