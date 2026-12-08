// CORTEX_SMOKE=talk-to-cortex (T23b, debug only), prepared by `scripts/smoke-t23b.sh`: one /tmp area with
// `kpi-acqua.md` and two notes named `budget` in different folders; the fake Claude's `cortex` scenario
// calls `cortex_pin_note` through the turn's relay with the note named in the message.
// 1. «@cortex pinna kpi-acqua» in an area chat: from the tool result (the action's time in the log) to the
//    row in the Knowledge column's Pinned group, in ms; then the toast's Undo, and the row goes.
// 2. «@cortex pinna budget»: the tool answers `ambiguous`, nothing is pinned, no action is logged.
// Rust checks the action log and `tauri-areas.json`, prints the line and exits.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { useChats } from '../state/chats'
import { useCortex } from '../state/cortex'
import { useFiles } from '../state/files'
import { usePins } from '../state/pins'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

const pinnedRows = () => [...document.querySelectorAll<HTMLElement>('[data-testid="knowledge-sources"] [data-group="pinned"] [data-testid="pinned-note"]')].map((r) => r.dataset.path ?? '')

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
    const offs = [usePins.subscribe(check), useCortex.subscribe(check), useChats.subscribe(check)]
    const iv = setInterval(check, 5)
    const to = setTimeout(() => done(new Error(`waiting for ${what}`)), ms)
  })
}

const pinActions = (chatId: string) => Object.values(useCortex.getState().actions).filter((a) => a.chatId === chatId && a.tool === 'cortex_pin_note')

export async function runCortexSmoke(api: IpcClient, boot: BootInfo) {
  const project = boot.projects.projects.find((p) => !p.missing)
  const report: Record<string, unknown> = {}
  try {
    if (!project) throw new Error('no area')
    const pid = project.id
    report.projectId = pid
    for (const s of [useChats, useCortex, usePins, useFiles] as const) s.getState().setApi(api)
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'files')
    await until('the Knowledge column', () => !!document.querySelector('[data-testid="knowledge-sources"] [data-testid="knowledge-note"]'))
    if (pinnedRows().length) throw new Error('the Pinned group shows with no pins')

    // The area chat: the message goes through the store's send, as the composer does.
    const chatId = await useChats.getState().newChat(pid)
    if (!chatId) throw new Error('no chat')
    useWork.getState().setPane(pid, 'files')
    let seenAt = 0
    const seen = until('kpi-acqua.md in the Pinned group', () => {
      if (!pinnedRows().includes('kpi-acqua.md')) return false
      seenAt = Date.now()
      return true
    })
    if (!(await useChats.getState().send(pid, chatId, '@cortex pinna kpi-acqua'))) throw new Error('not sent')
    await seen
    await until('the pin action', () => pinActions(chatId).length === 1)
    const pin = pinActions(chatId)[0]
    report.pinnedMs = Math.max(0, seenAt - Date.parse(pin.at))
    await until('the first turn to end', () => !useChats.getState().turns[chatId])
    const conv = useChats.getState().convs[chatId]
    const marked = conv?.messages.filter((m) => m.via === 'cortex').length ?? 0
    if (marked < 2) throw new Error(`only ${marked} messages marked Cortex`)
    if (conv?.claudeSessionID) throw new Error('the chat agent’s session was set by a Cortex turn')

    // Undo from the toast.
    await until('the toast', () => !!document.querySelector('[data-testid="toast"]'))
    const undo = [...document.querySelectorAll<HTMLButtonElement>('[data-testid="toast"] button')].find((b) => b.textContent === 'Undo')
    if (!undo) throw new Error('no Undo in the toast')
    undo.click()
    await until('the row to go', () => !pinnedRows().includes('kpi-acqua.md') && useCortex.getState().actions[pin.id]?.state === 'undone')
    report.undone = (await api.pinsGet(pid)).paths.length === 0

    // An ambiguous name: Cortex acts on nothing.
    const before = Object.keys(useCortex.getState().actions).length
    if (!(await useChats.getState().send(pid, chatId, '@cortex pinna budget'))) throw new Error('second message not sent')
    await until('the second turn to end', () => !useChats.getState().turns[chatId] && (useChats.getState().convs[chatId]?.messages.length ?? 0) > (conv?.messages.length ?? 0) + 1)
    await until('the chat reread', () => useChats.getState().convs[chatId]?.messages.some((m) => m.tool?.resultPreview?.includes('"ambiguous"')) ?? false)
    report.ambiguousAnswered = true
    const pinsNow = (await api.pinsGet(pid)).paths.length
    report.ambiguousActed = Object.keys(useCortex.getState().actions).length - before + pinsNow
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeCortexReport(report)
}
