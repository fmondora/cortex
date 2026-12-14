// T24a smoke (CORTEX_SMOKE=terminal-mode, debug only, fake Claude): a new Claude Code terminal with no
// chat, one line (the linked chat is born), Plan chosen for the terminal (Claude restarts in the same
// tab), then a Shell. Rust rereads the fake's log, the chat on disk and the Shell's argv, and exits.

import type { IpcClient } from '../ipc/client'
import type { ChatMode, Project, TerminalModeSmoke } from '../ipc/types'

const PROMPT = 'claude-finto pronto> '

/** Bytes of one process, and a wait on a condition over them (no fixed sleeps). */
function screen() {
  const decoder = new TextDecoder()
  let text = ''
  const waiters: { pred: (t: string) => boolean; done: () => void }[] = []
  const sink = (b: Uint8Array) => {
    text += decoder.decode(b, { stream: true })
    for (const w of [...waiters]) if (w.pred(text)) w.done()
  }
  const until = (what: string, pred: (t: string) => boolean, ms = 10_000) =>
    new Promise<void>((resolve, reject) => {
      if (pred(text)) return resolve()
      const timer = setTimeout(() => reject(new Error(`${what}: not seen in ${ms} ms`)), ms)
      const w = {
        pred,
        done: () => {
          clearTimeout(timer)
          waiters.splice(waiters.indexOf(w), 1)
          resolve()
        },
      }
      waiters.push(w)
    })
  return { sink, until, prompts: () => text.split(PROMPT).length - 1 }
}

async function poll<T>(what: string, f: () => Promise<T | null>, ms = 5_000): Promise<T> {
  const end = Date.now() + ms
  for (;;) {
    const v = await f()
    if (v !== null) return v
    if (Date.now() > end) throw new Error(`${what}: not within ${ms} ms`)
    await new Promise((r) => setTimeout(r, 25))
  }
}

export async function runTerminalModeSmoke(api: IpcClient, projects: Project[]) {
  const project = projects.find((p) => !p.missing)
  const report: TerminalModeSmoke = { projectId: project?.id ?? '', claudeId: '', shellId: '', chatId: null, linkedChatMode: null, restartMs: -1, error: null }
  try {
    if (!project) throw new Error('no area')
    const pid = project.id
    // 1. A Claude Code terminal from «New terminal»: no chat. T36: Read picked explicitly (the user's default is
    // Full now, with no `--permission-mode`; this smoke checks the explicit mode path).
    const first = screen()
    const info = await api.openTerminal(pid, 'claude', {}, 80, 24, false, first.sink, { profile: 'readOnly' })
    report.claudeId = info.terminal.id
    if (info.terminal.chatID) throw new Error('the new terminal already has a chat')
    await first.until('the fake Claude prompt', () => first.prompts() >= 1)
    // 2. Enter: the linked chat is born, in the mode the process was started with.
    await api.writeTerminal(info.terminal.id, 'ciao\r')
    await first.until('the echo', (t) => t.includes('eco: ciao') && first.prompts() >= 2)
    const chatId = await poll('the linked chat', async () => {
      const t = (await api.listTerminals(pid)).terminals.find((x) => x.terminal.id === info.terminal.id)
      return t?.terminal.chatID ?? null
    })
    report.chatId = chatId
    report.linkedChatMode = (await api.loadChat(pid, chatId)).mode as ChatMode
    // 3. Plan on the terminal's tab: Claude restarts in the same tab, resuming the session.
    const second = screen()
    const t0 = performance.now()
    await api.setTerminalMode(pid, info.terminal.id, 'plan', false, 80, 24, second.sink)
    report.restartMs = Math.round(performance.now() - t0)
    await second.until('the restarted fake Claude prompt', () => second.prompts() >= 1)
    // 4. A Shell: its argv must not change.
    const shell = screen()
    const s = await api.openTerminal(pid, 'shell', {}, 80, 24, false, shell.sink)
    report.shellId = s.terminal.id
    await shell.until('the shell output', (t) => t.length > 0)
  } catch (e) {
    report.error = String((e as Error)?.message ?? e)
  }
  await api.smokeTerminalModeReport(report).catch(() => undefined)
}
