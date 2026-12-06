// CORTEX_SMOKE=terminal-theme (T10b, solo debug): apre la shell (`/bin/zsh` dalle impostazioni del
// terminale, HOME finto in /tmp) in un'istanza xterm vera con i colori del tema, scrive `echo a` e
// `false`, conta i segni (OSC 133) e chiede a Rust di controllare che HOME sia intatta.

import type { IpcClient } from '../ipc/client'
import type { Project } from '../ipc/types'
import { useWork } from '../state/work'
import { ANSI_KEYS, CLASSIC_ANSI, MIN_CONTRAST, parseHex } from './palette'
import { createEntry } from './registry'

const noop = () => undefined

export async function runTerminalThemeSmoke(api: IpcClient, projects: Project[]) {
  let fail: string | null = null
  let ansi16 = false
  let marks = 0
  let errorMarks = 0
  try {
    const project = projects.find((p) => !p.missing)
    if (!project) throw new Error('nessun progetto')
    const settings = await api.terminalSettings()
    useWork.setState({ terminalSettings: settings })
    const entry = createEntry(project.id, settings, 'dom', document.documentElement, {
      input: noop,
      resize: noop,
      search: noop,
      zoom: noop,
      rendererChanged: noop,
    })
    const theme = entry.term.options.theme as Record<string, string | undefined>
    ansi16 =
      ANSI_KEYS.every((k) => !!theme[k] && parseHex(theme[k] as string) !== null) &&
      ANSI_KEYS.some((k) => theme[k] !== CLASSIC_ANSI[k]) &&
      entry.term.options.minimumContrastRatio === MIN_CONTRAST
    entry.marks.setProgram('shell')
    let last = Date.now()
    const info = await api.openTerminal(project.id, 'shell', {}, 100, 30, false, (b) => {
      last = Date.now()
      entry.write(b)
    })
    const id = info.terminal.id
    entry.target = id
    const until = async (what: string, pred: () => boolean, ms = 10_000) => {
      const deadline = Date.now() + ms
      while (!pred()) {
        if (Date.now() > deadline) throw new Error(`in attesa di ${what}`)
        await new Promise((r) => setTimeout(r, 50))
      }
    }
    // Il prompt: qualcosa è arrivato e poi 400 ms di quiete.
    await until('il prompt', () => entry.term.buffer.active.length > 0 && Date.now() - last > 400)
    const count = () => {
      const l = entry.marks.list('shell')
      return { n: l.length, err: l.filter((m) => m.error).length }
    }
    await api.writeTerminal(id, 'echo a\r')
    await until('il segno di «echo a»', () => count().n >= 1)
    await api.writeTerminal(id, 'false\r')
    await until('il segno di «false» con errore', () => count().n >= 2 && count().err >= 1)
    // Un attimo: niente segni in più dopo il prompt nuovo.
    await new Promise((r) => setTimeout(r, 300))
    ;({ n: marks, err: errorMarks } = count())
  } catch (e) {
    fail = String((e as Error)?.message ?? e)
  }
  await api.smokeTerminalThemeReport(ansi16, marks, errorMarks, fail).catch(() => undefined)
}
