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
    if (!project) throw new Error('fonderia project missing')
    const pid = project.id

    // The pipeline as the user opens it: bar 2 › Agents › Pipeline card.
    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'agents')
    useAgentic.getState().go(pid, { type: 'map' })
    report.cardShown = await until(() => !!q('[data-testid=card-pipelines]'))
    useAgentic.getState().go(pid, { type: 'pipeline', id: SMOKE_PIPELINE })
    report.boardRendered = await until(() => document.querySelectorAll('[data-testid=pipeline-board] [data-testid^=node-]').length === 12)

    // Start: there is a COMMAND, so the inline confirmation.
    const page = q('[data-testid=pipeline-page]')
    const start = page && button(page, 'Start')
    if (!start) throw new Error('Start missing')
    start.click()
    const confirm = await until(() => !!q('[role=group][aria-label^="Runs a command"]'))
    report.confirmAsked = confirm
    const group = q('[role=group][aria-label^="Runs a command"]')
    const ok = group && button(group, 'Start')
    if (!ok) throw new Error('confirmation missing')
    ok.click()

    report.gateShown = await until(() => q(`[data-testid=node-${SMOKE_GATE}]`)?.dataset.state === 'gate' && !!q(`[data-testid=gate-actions-${SMOKE_GATE}]`), 30_000)
    runId = Object.values(usePipelines.getState().runs).find((r) => r.record.pipelineId === SMOKE_PIPELINE && r.live)?.record.id ?? ''
    report.whereNow = q('[data-testid=where-now]')?.textContent ?? ''
    report.notaryShown = q('[data-testid=notary-check]')?.dataset.ok === 'true'
    report.attentionShown = await until(() => useAttention.getState().attentions.some((a) => a.kind === 'pipelineGate' && a.source.id === `${runId}:${SMOKE_GATE}`))
    report.runningShown = await until(() => useAttention.getState().running.some((r) => r.kind === 'pipeline' && r.sourceId === runId))

    // «Read with AI» from the pipeline page: the fake's proposal, validated, gets accepted.
    const read0 = page && button(page, 'Read with AI')
    if (!read0) throw new Error('Read with AI missing')
    read0.click()
    report.proposalValid = await until(() => q('[data-testid=proposal]')?.dataset.valid === 'true', 30_000)
    report.weaknesses = document.querySelectorAll('[data-testid=weaknesses] li').length
    report.filesRead = usePipelines.getState().reads[pid]?.files.length ?? 0
    const read = q('[data-testid=read-with-ai]')
    const accept = read && button(read, 'Accept')
    if (!accept) throw new Error('Accept missing')
    accept.click()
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
