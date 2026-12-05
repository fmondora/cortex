// CORTEX_SMOKE=files (T4, solo debug): misura dal vivo, nella finestra di prova nascosta, i criteri
// della scheda File e li manda a Rust (`smoke_files_report`), che controlla le soglie ed esce.
// Il progetto lo prepara `scripts/smoke-t4.sh` in /tmp: 2.000 note, `big/200k.md`, `big/2m.md`
// (la prima riga di ognuna contiene un segno riconoscibile), `watch.md`.
//
// - scanMaxTaskMs: il task più lungo sul thread della UI mentre Rust scansiona e l'albero si
//   disegna (il ritardo più grande di un timer da 4 ms che si riarma).
// - firstFrame200kMs / firstFrame2mMs: da `openFile` al segno nel DOM di CodeMirror.
// - keyMedianMs: 40 tasti nella nota da 2 MB (transazione + layout forzato), la mediana.
// - saved: l'autosalvataggio arriva sul disco.
// - watchNoteMs / watchTreeMs: un file scritto da fuori aggiorna la nota aperta e l'albero.

import type { IpcClient } from '../ipc/client'
import type { Project } from '../ipc/types'
import { docKey, editorOf, useFiles } from '../state/files'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { fileIndex } from './tree'

export const SMOKE_MARK_200K = 'CORTEX-SEGNO-200K'
export const SMOKE_MARK_2M = 'CORTEX-SEGNO-2M'

/** Aspetta che `cond` sia vera: ricontrolla a ogni cambio del DOM o dello store, al massimo `ms`. */
function until(cond: () => boolean, ms = 10_000): Promise<boolean> {
  if (cond()) return Promise.resolve(true)
  return new Promise((resolve) => {
    let done = false
    const finish = (v: boolean) => {
      if (done) return
      done = true
      obs.disconnect()
      off()
      clearInterval(iv)
      clearTimeout(to)
      resolve(v)
    }
    const check = () => cond() && finish(true)
    const obs = new MutationObserver(check)
    obs.observe(document.body, { childList: true, subtree: true, characterData: true })
    const off = useFiles.subscribe(check)
    const iv = setInterval(check, 5) // a finestra nascosta è lento: contano observer e store
    const to = setTimeout(() => finish(false), ms)
  })
}

const editorText = (path: string) => document.querySelector(`[data-testid="note-editor"][data-path="${CSS.escape(path)}"] .cm-content`)?.textContent ?? ''

/** Cede il thread per un giro del ciclo degli eventi senza timer (a finestra nascosta WebKit
 * allinea i `setTimeout` a ~1 s, anche quelli da 0 ms). */
const yieldTask = () =>
  new Promise<void>((resolve) => {
    const ch = new MessageChannel()
    ch.port1.onmessage = () => {
      ch.port1.close()
      resolve()
    }
    ch.port2.postMessage(0)
  })

/**
 * Battito sul thread della UI: un messaggio su MessageChannel che si rimanda da solo (niente timer,
 * vedi `yieldTask`). Il buco più grande fra due battiti è il task più lungo che l'ha bloccato;
 * `beats` dice che il battito c'era davvero.
 */
function heartbeat() {
  const ch = new MessageChannel()
  let last = performance.now()
  let max = 0
  let beats = 0
  let on = true
  ch.port1.onmessage = () => {
    const now = performance.now()
    max = Math.max(max, now - last)
    last = now
    beats++
    if (on) ch.port2.postMessage(0)
  }
  ch.port2.postMessage(0)
  return {
    reset() {
      last = performance.now()
      max = 0
      beats = 0
    },
    stop() {
      on = false
      ch.port1.close()
      return { max, beats }
    },
  }
}

const round = (n: number) => Math.round(n * 10) / 10
const median = (xs: number[]) => {
  const s = [...xs].sort((a, b) => a - b)
  return s.length ? s[Math.floor(s.length / 2)] : NaN
}

export async function runFilesSmoke(api: IpcClient, project: Project) {
  const pid = project.id
  const report: Record<string, unknown> = {}
  // Se qualcosa si incastra, il rapporto parte comunque prima del timeout di Rust (30 s), con la fase.
  let sent = false
  const send = () => {
    if (sent) return
    sent = true
    clearTimeout(watchdog)
    void api.smokeFilesReport(report)
  }
  const watchdog = setTimeout(() => {
    report.error = `fermo in «${String(report.stage)}»`
    send()
  }, 25_000)
  try {
    report.stage = 'scansione'
    const files = useFiles.getState()
    files.setApi(api)
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'files')
    // L'editor in anticipo, come quando si apre la scheda File.
    await import('./NoteEditor')

    // 1. Scansione di 2.000 note: il thread della UI resta libero.
    const beat = heartbeat()
    for (let i = 0; i < 20; i++) await yieldTask()
    beat.reset()
    const t0 = performance.now()
    await files.loadTree(pid)
    const tree = useFiles.getState().trees[pid]
    await until(() => !!document.querySelector('[data-testid="files-count"]'))
    for (let i = 0; i < 5; i++) await yieldTask()
    report.scanMs = round(performance.now() - t0)
    const hb = beat.stop()
    report.scanMaxTaskMs = round(hb.max)
    report.scanBeats = hb.beats
    if (hb.beats < 10) throw new Error(`battito assente durante la scansione (${hb.beats})`)
    report.notes = tree?.notes ?? 0
    report.files = tree?.files ?? 0

    report.stage = 'primo fotogramma'
    // 2. Primo fotogramma: dal comando al testo nel DOM.
    const first = async (path: string, mark: string) => {
      const t = performance.now()
      useFiles.getState().openFile(pid, path)
      const ok = await until(() => editorText(path).includes(mark))
      return ok ? round(performance.now() - t) : -1
    }
    report.firstFrame200kMs = await first('big/200k.md', SMOKE_MARK_200K)
    report.firstFrame2mMs = await first('big/2m.md', SMOKE_MARK_2M)

    report.stage = 'tasti'
    // 3. Tasti nella nota da 2 MB.
    const k2 = docKey(pid, 'big/2m.md')
    const view = editorOf(k2)?.view as import('@codemirror/view').EditorView | undefined
    if (!view) throw new Error('editor della nota da 2 MB non trovato')
    const needle = `cortex-tasti-${Date.now()}-`
    const keys = needle.padEnd(40, 'x')
    const times: number[] = []
    view.focus()
    view.dispatch({ selection: { anchor: 0 } })
    for (let i = 0; i < keys.length; i++) {
      const t = performance.now()
      view.dispatch({ changes: { from: i, insert: keys[i] }, selection: { anchor: i + 1 }, userEvent: 'input.type' })
      void view.contentDOM.getBoundingClientRect()
      void view.coordsAtPos(i + 1)
      times.push(performance.now() - t)
      await yieldTask()
    }
    report.keyMedianMs = round(median(times))
    report.keyMaxMs = round(Math.max(...times))

    report.stage = 'salvataggio'
    // 4. L'autosalvataggio arriva sul disco (entro qualche secondo).
    const deadline = Date.now() + 8000
    let saved = false
    // Ogni domanda a Rust è già un giro: niente timer (vedi `yieldTask`).
    while (!saved && Date.now() < deadline) saved = await api.smokeFilesContains(pid, 'big/2m.md', keys)
    report.saved = saved

    report.stage = 'osservatore'
    // 5. Osservatore: la nota aperta (non sporca) si aggiorna da sola.
    useFiles.getState().openFile(pid, 'watch.md')
    await until(() => editorText('watch.md').includes('Da guardare'))
    const stamp = `modificata-da-fuori-${Date.now()}`
    let t = performance.now()
    await api.smokeFilesWrite(pid, 'watch.md', `# Da guardare\n\n${stamp}\n`)
    report.watchNoteMs = (await until(() => editorText('watch.md').includes(stamp), 3000)) ? round(performance.now() - t) : -1

    // …e un file nuovo compare nell'albero.
    const fresh = `nuova-da-fuori-${Date.now()}.md`
    t = performance.now()
    await api.smokeFilesWrite(pid, fresh, '# Nuova\n')
    const inTree = () => {
      const tr = useFiles.getState().trees[pid]
      return !!tr && fileIndex(tr.nodes).has(fresh)
    }
    report.watchTreeMs = (await until(inTree, 3000)) ? round(performance.now() - t) : -1
    delete report.stage
  } catch (e) {
    report.error = e instanceof Error ? e.message : String((e as { message?: string })?.message ?? e)
  }
  send()
}
