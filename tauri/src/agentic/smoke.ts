// CORTEX_SMOKE=agentic (T6, solo debug): nella finestra di prova nascosta, con i progetti preparati
// da `scripts/smoke-t6.sh` in /tmp (ricco, minimale, vuoto, grande), prova la mappa dal vivo e manda
// il rapporto a Rust (`smoke_agentic_report`), che ricontrolla dal disco ed esce.
//
// - dati veri per «Usato da»: una chat del progetto ricco rinominata «Giro col revisore» e un bot
//   (template Tester) abilitato sul progetto, con «revisore» nella SOUL.md;
// - mapRendered / counts: la mappa disegnata e i conteggi delle schede;
// - usedByChat / usedByBot: il dettaglio del revisore li mostra;
// - conflictBanner: bozza nel dettaglio, il file cambia da fuori, salvataggio → banner, niente scritto;
// - emptyState: il progetto vuoto mostra «Nessun sistema agentico trovato»;
// - bigScanMs: la scansione del repo da 5.000 file (comando intero, IPC compreso).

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
  const ricco = byName('ricco')
  try {
    const vuoto = byName('vuoto')
    const grande = byName('grande')
    if (!ricco || !vuoto || !grande) throw new Error('progetti di prova mancanti')

    // Dati veri per «Usato da»: una chat e un bot abilitato che citano il revisore.
    const chat = await api.createChat(ricco.id)
    await api.renameChat(ricco.id, chat.id, 'Giro col revisore')
    const bots = useBots.getState()
    bots.setApi(api)
    await bots.loadCatalog()
    const tester = useBots.getState().templates.find((t) => t.key === 'tester')
    if (!tester) throw new Error('template tester mancante')
    const v = await bots.create({ ...tester.draft, enabledProjects: [], triggers: { ...tester.draft.triggers, schedules: [] } })
    if (!v) throw new Error(useBots.getState().error ?? 'bot non creato')
    await bots.setEnabled(v.config.id, ricco.id, true)
    const place = `bot:${v.config.id}`
    const soul = await api.readFile(place, 'SOUL.md')
    await api.writeNote(place, 'SOUL.md', `${soul.text ?? ''}\nPrima di approvare, chiedi al revisore.\n`, soul.hash, { encoding: soul.encoding, bom: soul.bom, newline: soul.newline })

    // La mappa del progetto ricco, come la apre l'utente: barra 2 › Agenti › Mappa.
    useApp.getState().select({ kind: 'project', id: ricco.id })
    useWork.getState().setPane(ricco.id, 'agents')
    useAgentic.getState().go(ricco.id, { type: 'map' })
    report.mapRendered = await until(() => !!q('[data-testid=agentic-map] [data-testid=card-agents]'))
    const counts: Record<string, number> = {}
    document.querySelectorAll('[data-testid^=card-]').forEach((el) => {
      counts[(el.getAttribute('data-testid') ?? '').slice(5)] = Number(el.getAttribute('data-count'))
    })
    report.counts = counts
    report.runningStrip = !!q('[data-testid=running-strip]')
    report.mcpStates = [...document.querySelectorAll('[data-testid=mcp-state]')].map((e) => e.textContent)
    report.homeLeak = JSON.stringify(useAgentic.getState().maps[ricco.id] ?? {}).includes('fuori-segreto')

    // Dettaglio del revisore: «Usato da» con la chat e il bot.
    useAgentic.getState().go(ricco.id, { type: 'agent', path: SMOKE_AGENT })
    await until(() => !!q('[data-testid=agent-detail] [data-testid=used-by]'))
    await until(() => document.querySelectorAll('[data-testid=used-by] li[data-kind]').length >= 2, 5000)
    const used = [...document.querySelectorAll('[data-testid=used-by] li[data-kind]')].map((e) => e.getAttribute('data-kind'))
    report.usedBy = used
    report.usedByChat = used.includes('chat')
    report.usedByBot = used.includes('bot')
    report.memories = document.querySelectorAll('[data-testid=memories] li').length

    // Conflitto: una bozza, il file cambia da fuori, poi «Salva».
    const ag = useAgentic.getState()
    ag.setDraft(ricco.id, SMOKE_AGENT, '---\nname: revisore\ndescription: la mia versione\n---\n')
    await api.smokeFilesWrite(ricco.id, SMOKE_AGENT, SMOKE_OUTSIDE)
    const saved = await useAgentic.getState().saveAgent(ricco.id, SMOKE_AGENT)
    report.saveRefused = !saved
    report.conflictBanner = await until(() => !!q('[data-testid=agent-conflict]'), 5000)

    // Progetto vuoto: stato vuoto.
    useApp.getState().select({ kind: 'project', id: vuoto.id })
    useWork.getState().setPane(vuoto.id, 'agents')
    report.emptyState = await until(() => (q('[data-testid=agentic-empty]')?.textContent ?? '').includes('Nessun sistema agentico trovato'))

    // Repo grande: la scansione intera, IPC compreso.
    await api.scanAgentic(grande.id)
    const t0 = performance.now()
    const big = await api.scanAgentic(grande.id)
    report.bigScanMs = Math.round((performance.now() - t0) * 10) / 10
    report.bigScanRustMs = Math.round(big.elapsedMs * 10) / 10
    report.bigAgents = big.agents.length
  } catch (e) {
    report.error = String(e)
  }
  await api.smokeAgenticReport(report, ricco?.id ?? '', SMOKE_AGENT, SMOKE_OUTSIDE)
}
