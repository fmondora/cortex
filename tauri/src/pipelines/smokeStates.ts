// CORTEX_SMOKE=pipeline-states (T22e, debug only): in the hidden test window, with the «Fonderia» with
// states prepared by `scripts/smoke-t22e.sh` in a git repo in /tmp and the fake Claude, tries live:
//
// - boardRendered: the pipeline page draws the agents' board with its 12 nodes;
// - Start (with the confirmation: there is a COMMAND gate) → the run reaches the first HITL gate;
// - statesShown / currentHighlighted / historyRows: the States view, «Plan written» highlighted as the
//   run's current state, one row in the state history (the plan step);
// - zoom200 / fitApplied: + up to 200 % (the layer scaled by 2), then Fit (the whole diagram inside);
// - popoverOpened / popoverClosed / focusReturned: Enter on the AIPlanner node opens its popover with
//   the agent file's description, Esc closes it and the focus is back on the node; a click outside
//   closes it too (popoverClosedOutside);
// then asks Rust (`smoke_states_report`) to recheck from disk and exit.

import type { IpcClient } from '../ipc/client'
import type { Project } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { flushStateSync } from '../state/resume'
import { usePipelines } from '../state/pipelines'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { fitView, percent } from './ZoomBoard'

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
const zoomOf = (testId: string) => Number(q(`[data-testid=${testId}]`)?.dataset.zoom ?? NaN)

export async function runStatesSmoke(api: IpcClient, projects: Project[]) {
  const report: Record<string, unknown> = {}
  const project = projects.find((p) => p.name === 'fonderia')
  let runId = ''
  try {
    if (!project) throw new Error('fonderia project missing')
    const pid = project.id

    useApp.getState().select({ kind: 'project', id: pid })
    useWork.getState().setPane(pid, 'agents')
    useAgentic.getState().go(pid, { type: 'map' })
    await until(() => !!q('[data-testid=card-pipelines]'))
    useAgentic.getState().go(pid, { type: 'pipeline', id: SMOKE_PIPELINE })
    report.boardRendered = await until(() => document.querySelectorAll('[data-testid=pipeline-board] [data-testid^=node-]').length === 12)

    const page = q('[data-testid=pipeline-page]')
    const start = page && button(page, 'Start')
    if (!start) throw new Error('Start missing')
    start.click()
    await until(() => !!q('[role=group][aria-label^="Runs a command"]'))
    const group = q('[role=group][aria-label^="Runs a command"]')
    const ok = group && button(group, 'Start')
    if (!ok) throw new Error('confirmation missing')
    ok.click()
    report.gateShown = await until(() => q(`[data-testid=node-${SMOKE_GATE}]`)?.dataset.state === 'gate', 30_000)
    runId = Object.values(usePipelines.getState().runs).find((r) => r.record.pipelineId === SMOKE_PIPELINE && r.live)?.record.id ?? ''

    // The States view: the current state and its history.
    q('[data-testid=board-mode-states]')?.click()
    report.statesShown = await until(() => document.querySelectorAll('[data-testid=states-diagram] [data-testid^=state-]').length === 13)
    report.currentHighlighted = await until(() => q('[data-testid="state-planned"]')?.dataset.current === 'true' && document.querySelectorAll('[data-current=true]').length === 1)
    await until(() => document.querySelectorAll('[data-testid=state-history-row]').length >= 1)
    report.historyRows = document.querySelectorAll('[data-testid=state-history-row]').length
    report.historyTo = q('[data-testid=state-history-row]')?.dataset.to ?? ''

    // Zoom to 200 % with +, then Fit.
    const zin = q('[data-testid=states-board]')?.parentElement?.querySelector<HTMLButtonElement>('button[aria-label="Zoom in"]')
    if (!zin) throw new Error('zoom buttons missing')
    for (let i = 0; i < 8 && zoomOf('states-board') < 200; i++) {
      zin.click()
      await until(() => !Number.isNaN(zoomOf('states-board')), 1000)
    }
    const layer = () => q('[data-testid=states-board-layer]')
    report.zoom200 = await until(() => zoomOf('states-board') === 200 && /scale\(2\)/.test(layer()?.style.transform ?? ''), 3000)
    const fit = q('[data-testid=states-board]')?.parentElement && button(q('[data-testid=states-board]')!.parentElement!, 'Fit')
    if (!fit) throw new Error('Fit missing')
    fit.click()
    const box = q('[data-testid=states-board]')!
    const l = layer()!
    const want = percent(fitView(parseFloat(l.style.width), parseFloat(l.style.height), box.clientWidth, box.clientHeight).z)
    report.fitPercent = want
    report.fitApplied = await until(() => zoomOf('states-board') === want && want < 200 && want >= 25, 3000)
    report.zoomRemembered = await until(() => usePipelines.getState().boards[`${pid}|${SMOKE_PIPELINE}`]?.zoom === want, 3000)

    // The popover, from the agents' board: Enter on the node, Esc, focus back; a click outside.
    q('[data-testid=board-mode-agents]')?.click()
    await until(() => !!q('[data-testid=node-plan]'))
    const node = q('[data-testid=node-plan]')!
    node.focus()
    node.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    report.popoverOpened = await until(() => {
      const pop = q('[data-testid=agent-popover]')
      const facts = pop?.querySelector('[data-testid=popover-facts]')?.textContent ?? ''
      return !!pop && facts.includes('Piano e specifica viva') && facts.includes('sonnet') && facts.includes('AIPlanner.md') && pop.contains(document.activeElement)
    }, 5000)
    q('[data-testid=agent-popover]')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    report.popoverClosed = await until(() => !q('[data-testid=agent-popover]'), 3000)
    report.focusReturned = document.activeElement === q('[data-testid=node-plan]')
    q('[data-testid=node-plan]')?.click()
    await until(() => !!q('[data-testid=agent-popover]'), 3000)
    q('[data-testid=timeline]')?.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }))
    report.popoverClosedOutside = await until(() => !q('[data-testid=agent-popover]'), 3000)
  } catch (e) {
    report.error = e instanceof Error ? e.message : String(e)
  }
  // The board's zoom and view reach tauri-state.json before the exit (the script reads them).
  await flushStateSync()
  await api.smokeStatesReport(report, project?.id ?? '', SMOKE_PIPELINE, runId, SMOKE_GATE)
}
