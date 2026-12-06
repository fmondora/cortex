// «In esecuzione ora»: chi l'ha avviata, da quanto gira, Ferma. In testa alle Attenzioni e, intera,
// nella pagina «In corso».

import { useEffect, useState } from 'react'
import { Square } from 'lucide-react'
import type { RunningItem } from '../ipc/types'
import { useAttention } from '../state/attention'
import { useApp } from '../state/store'
import { elapsed, RUNNING_KIND_LABEL, starterLabel } from './model'
import { openSource } from './navigate'
import { useBotList } from '../state/bots'
import { L, T } from '../ui/labels'
import { useWork } from '../state/work'
import { DEFAULT_MAX_LIVE_AGENTS } from '../ipc/types'

/** Un orologio che batte ogni secondo, solo finché la lista è a schermo. */
function useNow(active: boolean) {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (!active) return
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [active])
  return now
}

function Row({ item, now }: { item: RunningItem; now: number }) {
  const stop = useAttention((s) => s.stop)
  const project = useApp((s) => (item.projectId ? s.boot?.projects.projects.find((p) => p.id.toUpperCase() === item.projectId!.toUpperCase()) : undefined))
  const bots = useBotList()
  const bot = item.botId ? bots.find((b) => b.config.id.toUpperCase() === item.botId!.toUpperCase()) : undefined
  const names = bots.map((b) => ({ id: b.config.id, name: b.config.name }))
  const where = [RUNNING_KIND_LABEL[item.kind], bot?.config.name, project?.name].filter(Boolean).join(' · ')
  return (
    <li data-testid="running-row" className="flex items-center gap-3 rounded-xl border border-line bg-panel px-3.5 py-2.5">
      <span aria-hidden className="size-2 shrink-0 animate-pulse rounded-full bg-[var(--run)]" />
      <button type="button" onClick={() => openSource(item.projectId, { type: item.kind, id: item.sourceId }, item.botId)} className="min-w-0 flex-1 text-left">
        <span className="block truncate text-[13.5px] font-medium">{item.title}</span>
        <span className="block truncate text-[12px] text-muted">
          {where} · {starterLabel(item.startedBy, { bots: names })} · da {elapsed(item.startedAt, now)}
        </span>
      </button>
      <button
        type="button"
        onClick={() => void stop(item.id)}
        aria-label={`Ferma ${item.title}`}
        className="flex shrink-0 items-center gap-1.5 rounded-full border border-line px-2.5 py-1 text-[12px] text-muted transition-colors hover:border-fg/40 hover:text-fg"
      >
        <Square className="size-3" aria-hidden />
        Ferma
      </button>
    </li>
  )
}

export function RunningList({ compact = false, filter, emptyText }: { compact?: boolean; filter?: (r: RunningItem) => boolean; emptyText?: string }) {
  const all = useAttention((s) => s.running)
  const running = filter ? all.filter(filter) : all
  const now = useNow(running.length > 0)
  if (running.length === 0) return compact ? null : <p className="text-[14px] text-muted">{emptyText ?? 'Niente in esecuzione adesso.'}</p>
  return (
    <section aria-label={L.runningNow}>
      {compact && <h2 className="mb-2 text-[12.5px] font-semibold text-muted">{L.runningNow} · {running.length}</h2>}
      <ul className="flex flex-col gap-1.5">
        {running.map((r) => (
          <Row key={r.id} item={r} now={now} />
        ))}
      </ul>
    </section>
  )
}

/** T10a: «Agenti vivi: 3 di 6», più i turni di chat in corso. */
export function LiveAgents() {
  const running = useAttention((s) => s.running)
  const max = useWork((s) => s.terminalSettings.maxLiveAgents ?? DEFAULT_MAX_LIVE_AGENTS)
  const agents = running.filter((r) => r.kind === 'terminal').length
  const chats = running.filter((r) => r.kind === 'chatTurn').length
  return (
    <p className="mb-4 text-[13px] text-muted" data-testid="live-agents">
      {T.liveAgents(agents, max)}
      {chats > 0 && ` · ${chats === 1 ? '1 turno di chat in corso' : `${chats} turni di chat in corso`}`}
    </p>
  )
}

export function RunningPage() {
  const error = useAttention((s) => s.error)
  const n = useAttention((s) => s.running.length)
  return (
    <div className="mx-auto w-full max-w-[var(--read)] px-10 py-12">
      <h1 className="text-[26px] leading-tight font-semibold tracking-tight">{L.running}</h1>
      <p className="mt-2 mb-6 text-[14px] text-muted">{n === 0 ? 'Turni di chat, agenti nei terminali e Sessioni che lavorano: qui, con Ferma.' : `${n} ${n === 1 ? 'cosa lavora' : 'cose lavorano'} adesso.`}</p>
      {error && (
        <p role="alert" className="mb-4 rounded-xl border border-line bg-bubble px-4 py-2.5 text-[13px]">
          {error}
        </p>
      )}
      <LiveAgents />
      <RunningList />
    </div>
  )
}
