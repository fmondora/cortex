// CORTEX_SMOKE=agentic (T6, debug only): in the hidden test window, with the projects prepared by
// `scripts/smoke-t6.sh` in /tmp (rich, minimal, empty, large), tries the live map and sends the report
// to Rust (`smoke_agentic_report`), which rechecks from disk and exits.
//
// - real data for «Used by»: a chat of the rich project renamed «Giro col revisore» and a bot
//   (Tester template) enabled on the project, with «revisore» in its SOUL.md;
// - mapRendered / counts: the map drawn and the card counts;
// - usedByChat / usedByBot: the reviewer's detail shows them;
// - conflictBanner: draft in the detail, the file changes outside, save → banner, nothing written;
// - emptyState: the empty project shows the empty state;
// - bigScanMs: the scan of the 5,000-file repo (whole command, IPC included).

import type { IpcClient } from '../ipc/client'
import type { Project } from '../ipc/types'
import { useAgentic } from '../state/agentic'
import { useBots } from '../state/bots'
import { useApp } from '../state/store'
import { useWork } from '../state/work'

export const SMOKE_AGENT = '.claude/agents/revisore.md'
export const SMOKE_OUTSIDE = '---\nname: revisore\ndescription: cambiato da fuori\n---\n'

function until(cond: () => boolean, ms = 10_000): Promise<boolean> {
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

const q = (sel: string) => document.querySelector(sel)

export async function runAgenticSmoke(api: IpcClient, projects: Project[]) {
  const report: Record<string, unknown> = {}
  const byName = (n: string) => projects.find((p) => p.name === n)
  const rich = byName('ricco')
  try {
    const empty = byName('vuoto')
    const large = byName('grande')
    if (!rich || !empty || !large) throw new Error('test projects missing')

    // Real data for «Used by»: a chat and an enabled bot that mention the reviewer.
    const chat = await api.createChat(rich.id)
    await api.renameChat(rich.id, chat.id, 'Giro col revisore')
    const bots = useBots.getState()
    bots.setApi(api)
    await bots.loadCatalog()
    const tester = useBots.getState().templates.find((t) => t.key === 'tester')
    if (!tester) throw new Error('template tester mancante')
    const v = await bots.create({ ...tester.draft, enabledProjects: [], triggers: { ...tester.draft.triggers, schedules: [] } })
    if (!v) throw new Error(useBots.getState().error ?? 'bot not created')
    await bots.setEnabled(v.config.id, rich.id, true)
    const place = `bot:${v.config.id}`
    const soul = await api.readFile(place, 'SOUL.md')
    await api.writeNote(place, 'SOUL.md', `${soul.text ?? ''}\nPrima di approvare, chiedi al revisore.\n`, soul.hash, { encoding: soul.encoding, bom: soul.bom, newline: soul.newline })

    // The rich project's map, as the user opens it: sidebar 2 › Agents › Map.
    useApp.getState().select({ kind: 'project', id: rich.id })
    useWork.getState().setPane(rich.id, 'agents')
    useAgentic.getState().go(rich.id, { type: 'map' })
    report.mapRendered = await until(() => !!q('[data-testid=agentic-map] [data-testid=card-agents]'))
    const counts: Record<string, number> = {}
    document.querySelectorAll('[data-testid^=card-]').forEach((el) => {
      counts[(el.getAttribute('data-testid') ?? '').slice(5)] = Number(el.getAttribute('data-count'))
    })
    report.counts = counts
    report.runningStrip = !!q('[data-testid=running-strip]')
    report.mcpStates = [...document.querySelectorAll('[data-testid=mcp-state]')].map((e) => e.textContent)
    report.homeLeak = JSON.stringify(useAgentic.getState().maps[rich.id] ?? {}).includes('fuori-segreto')

    // Reviewer detail: «Used by» with the chat and the bot.
    useAgentic.getState().go(rich.id, { type: 'agent', path: SMOKE_AGENT })
    await until(() => !!q('[data-testid=agent-detail] [data-testid=used-by]'))
    await until(() => document.querySelectorAll('[data-testid=used-by] li[data-kind]').length >= 2, 5000)
    const used = [...document.querySelectorAll('[data-testid=used-by] li[data-kind]')].map((e) => e.getAttribute('data-kind'))
    report.usedBy = used
    report.usedByChat = used.includes('chat')
    report.usedByBot = used.includes('bot')
    report.memories = document.querySelectorAll('[data-testid=memories] li').length

    // Conflict: a draft, the file changes outside, then «Save».
    const ag = useAgentic.getState()
    ag.setDraft(rich.id, SMOKE_AGENT, '---\nname: revisore\ndescription: la mia versione\n---\n')
    await api.smokeFilesWrite(rich.id, SMOKE_AGENT, SMOKE_OUTSIDE)
    const saved = await useAgentic.getState().saveAgent(rich.id, SMOKE_AGENT)
    report.saveRefused = !saved
    report.conflictBanner = await until(() => !!q('[data-testid=agent-conflict]'), 5000)

    // Empty project: empty state.
    useApp.getState().select({ kind: 'project', id: empty.id })
    useWork.getState().setPane(empty.id, 'agents')
    report.emptyState = await until(() => (q('[data-testid=agentic-empty]')?.textContent ?? '').includes('No agentic system found'))

    // Repo grande: la scansione intera, IPC compreso.
    await api.scanAgentic(large.id)
    const t0 = performance.now()
    const big = await api.scanAgentic(large.id)
    report.bigScanMs = Math.round((performance.now() - t0) * 10) / 10
    report.bigScanRustMs = Math.round(big.elapsedMs * 10) / 10
    report.bigAgents = big.agents.length
  } catch (e) {
    report.error = String(e)
  }
  await api.smokeAgenticReport(report, rich?.id ?? '', SMOKE_AGENT, SMOKE_OUTSIDE)
}
