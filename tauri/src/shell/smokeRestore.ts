// CORTEX_SMOKE=restore (T11, solo debug): due avvii con la stessa cartella dati in /tmp.
// Primo: progetto fixture, una shell `/bin/sh` lasciata viva, File su README.md; Rust sposta e
// ridimensiona la finestra ed esce (la shell diventa «in pausa · riavvio»).
// Secondo: aspetta la ripresa e chiede a Rust di contare i processi e controllare la finestra.

import type { IpcClient } from '../ipc/client'
import type { BootInfo } from '../ipc/types'
import { docKey, useFiles } from '../state/files'
import { flushStateSync } from '../state/resume'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

const FILE = 'README.md'
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))

async function until(what: string, pred: () => boolean, ms = 10_000) {
  const deadline = Date.now() + ms
  while (!pred()) {
    if (Date.now() > deadline) throw new Error(`in attesa di ${what}`)
    await sleep(50)
  }
}

export async function runRestoreSmoke(api: IpcClient, boot: BootInfo) {
  const project = boot.projects.projects.find((p) => !p.missing)
  const first = Object.keys(boot.state.projects).length === 0
  if (!project) {
    await (first ? api.smokeRestoreFirst('nessun progetto') : api.smokeRestoreReport('', 'none', '', false, 'nessun progetto')).catch(() => undefined)
    return
  }
  const pid = project.id
  const loaded = () => {
    const f = useFiles.getState()
    return f.open[pid] === FILE && f.docs[docKey(pid, FILE)]?.content != null
  }
  if (first) {
    try {
      useApp.getState().select({ kind: 'project', id: pid })
      const info = await api.openTerminal(pid, 'shell', {}, 80, 24, false, () => undefined)
      await useWork.getState().loadTerminals(pid)
      useWork.getState().selectTerminal(pid, info.terminal.id)
      await sleep(200)
      useWork.getState().setPane(pid, 'files')
      useFiles.getState().openFile(pid, FILE)
      await until('il file aperto', loaded)
      await sleep(50)
      await flushStateSync()
      await api.smokeRestoreFirst(null)
    } catch (e) {
      await api.smokeRestoreFirst(String((e as Error)?.message ?? e)).catch(() => undefined)
    }
    return
  }
  let error: string | null = null
  try {
    await until('la ripresa del file', loaded)
    await useWork.getState().loadTerminals(pid)
  } catch (e) {
    error = String((e as Error)?.message ?? e)
  }
  const sel = useApp.getState().selection
  const pane = useWork.getState().pane[pid] ?? 'chat'
  await api.smokeRestoreReport(pid, sel.kind, pane, loaded(), error).catch(() => undefined)
}
