// CORTEX_SMOKE=pipeline (T7, solo debug): nella finestra di prova nascosta, con la «Fonderia»
// preparata da `scripts/smoke-t7.sh` in un repo git in /tmp e il Claude finto, prova dal vivo:
//
// - boardRendered: la pagina della pipeline disegna la lavagna con tutti i nodi;
// - Avvia (con la conferma, perché c'è un cancello COMMAND) → il giro parte nel worktree;
// - gateShown: il primo cancello HITL («Validatore del piano») aspetta, con Approva / Respingi;
// - attentionShown: l'Attenzione del cancello è arrivata alla UI;
// - «Leggi con l'AI»: la proposta del finto è validata (proposalValid) e si accetta;
// poi chiede a Rust (`smoke_pipeline_report`) di ricontrollare dal disco ed uscire.

import type { IpcClient } from '../ipc/client'
import type { Project } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { useAttention } from '../state/attention'
import { usePipelines } from '../state/pipelines'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

export const SMOKE_PIPELINE = 'fonderia-cloudflare'
export const SMOKE_GATE = 'g-valida'

function until(cond: () => boolean, ms = 15_000): Promise<boolean> {
  if (cond()) return Promise.resolve(true)
  return new Promise((resolve) => {
    const start = Date.now()
    const iv = setInterval(() => {
      if (cond()) {
        clearInterval(iv)
        resolve(true)
      } else if (Date.now() - start > ms) {
        clearInterval(iv)
        resolve(false)
      }
    }, 25)
  })
}

const q = (sel: string) => document.querySelector<HTMLElement>(sel)
const button = (root: ParentNode, text: string) => [...root.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === text)

export async function runPipelineSmoke(api: IpcClient, projects: Project[]) {
  const report: Record<string, unknown> = {}
  const project = projects.find((p) => p.name === 'fonderia')
  let runId = ''
  let accepted = ''
  try {
    if (!project) throw new Error('progetto fonderia mancante')
    const pid = project.id

    // La pipeline come la apre l'utente: barra 2 › Agenti › scheda Pipeline.
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'agents')
    useAgentic.getState().go(pid, { type: 'map' })
    report.cardShown = await until(() => !!q('[data-testid=card-pipelines]'))
    useAgentic.getState().go(pid, { type: 'pipeline', id: SMOKE_PIPELINE })
    report.boardRendered = await until(() => document.querySelectorAll('[data-testid=pipeline-board] [data-testid^=node-]').length === 12)

    // Avvia: c'è un COMMAND, quindi la conferma in linea.
    const page = q('[data-testid=pipeline-page]')
    const avvia = page && button(page, 'Avvia')
    if (!avvia) throw new Error('Avvia mancante')
    avvia.click()
    const confirm = await until(() => !!q('[role=group][aria-label^="Esegue un comando"]'))
    report.confirmAsked = confirm
    const group = q('[role=group][aria-label^="Esegue un comando"]')
    const ok = group && button(group, 'Avvia')
    if (!ok) throw new Error('conferma mancante')
    ok.click()

    report.gateShown = await until(() => q(`[data-testid=node-${SMOKE_GATE}]`)?.dataset.state === 'gate' && !!q(`[data-testid=gate-actions-${SMOKE_GATE}]`), 30_000)
    runId = Object.values(usePipelines.getState().runs).find((r) => r.record.pipelineId === SMOKE_PIPELINE && r.live)?.record.id ?? ''
    report.whereNow = q('[data-testid=where-now]')?.textContent ?? ''
    report.notaryShown = q('[data-testid=notary-check]')?.dataset.ok === 'true'
    report.attentionShown = await until(() => useAttention.getState().attentions.some((a) => a.kind === 'pipelineGate' && a.source.id === `${runId}:${SMOKE_GATE}`))
    report.runningShown = await until(() => useAttention.getState().running.some((r) => r.kind === 'pipeline' && r.sourceId === runId))

    // «Leggi con l'AI» dalla pagina della pipeline: la proposta del finto, validata, si accetta.
    const leggi = page && button(page, "Leggi con l'AI")
    if (!leggi) throw new Error("Leggi con l'AI mancante")
    leggi.click()
    report.proposalValid = await until(() => q('[data-testid=proposal]')?.dataset.valid === 'true', 30_000)
    report.weaknesses = document.querySelectorAll('[data-testid=weaknesses] li').length
    report.filesRead = usePipelines.getState().reads[pid]?.files.length ?? 0
    const read = q('[data-testid=read-with-ai]')
    const accetta = read && button(read, 'Accetta')
    if (!accetta) throw new Error('Accetta mancante')
    accetta.click()
    const proposed = usePipelines.getState().reads[pid]?.draft?.id ?? ''
    report.acceptedPage = await until(() => {
      const p = useAgentic.getState().page[pid]
      return p?.type === 'pipeline' && p.id === proposed
    })
    accepted = usePipelines.getState().reads[pid]?.accepted ?? ''
  } catch (e) {
    report.error = e instanceof Error ? e.message : String(e)
  }
  await api.smokePipelineReport(report, project?.id ?? '', SMOKE_PIPELINE, runId, SMOKE_GATE, accepted)
}
