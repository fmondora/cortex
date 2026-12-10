// «Running now»: who started it, how long it has been running, Stop. At the top of Attention and, in
// full, on the «Running» page.

import { useEffect, useState } from 'react'
import { Square } from 'lucide-react'
import type { RunningItem } from '../ipc/types'
import { useAttention } from '../state/attention'
import { useApp } from '../state/store'
import { elapsed, groupByStarter, runningTitle, startedByText, whereText } from './model'
import { canOpenStarter, openSource, openStarter } from './navigate'
import { AreaMark } from '../shell/AreaMark'
import { L, T } from '../ui/labels'
import { useWork } from '../state/work'
import { DEFAULT_MAX_LIVE_AGENTS } from '../ipc/types'

/** A clock that ticks every second, only while the list is on screen. */
function useNow(active: boolean) {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (!active) return
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [active])
  return now
}

/** T12: three lines. 1 what (the title, never «X · X»), 2 who started it (clickable to the
 *  source), 3 where (project · folder) and for how long. */
function Row({ item, now }: { item: RunningItem; now: number }) {
  const stop = useAttention((s) => s.stop)
  const project = useApp((s) => (item.projectId ? s.boot?.projects.projects.find((p) => p.id.toUpperCase() === item.projectId!.toUpperCase()) : undefined))
  const title = runningTitle(item.title)
  const who = startedByText(item)
  const where = whereText(item, project?.name)
  return (
    <li data-testid="running-row" className="flex items-center gap-3 rounded-xl border border-line bg-panel px-3.5 py-2.5">
      <span aria-hidden className="size-2 shrink-0 animate-pulse rounded-full bg-[var(--run)]" />
      <div className="min-w-0 flex-1">
        <button type="button" data-testid="running-title" onClick={() => openSource(item.projectId, { type: item.kind, id: item.sourceId }, item.botId)} className="block max-w-full truncate text-left text-[13.5px] font-medium hover:underline">
          {title}
        </button>
        {canOpenStarter(item) ? (
          <button type="button" data-testid="running-starter" onClick={() => openStarter(item)} className="block max-w-full truncate text-left text-[12px] text-muted hover:text-fg hover:underline">
            {who}
          </button>
        ) : (
          <span data-testid="running-starter" className="block truncate text-[12px] text-muted">
            {who}
          </span>
        )}
        <span data-testid="running-where" className="flex min-w-0 items-center gap-1.5 text-[12px] text-muted">
          {/* T22c: the area it works in, with its mark. */}
          {project && <AreaMark area={project} size={14} />}
          <span className="truncate">{[where, T.runningFor(elapsed(item.startedAt, now))].filter(Boolean).join(' · ')}</span>
        </span>
      </div>
      <button
        type="button"
        onClick={() => void stop(item.id)}
        aria-label={`Stop ${title}`}
        className="flex shrink-0 items-center gap-1.5 rounded-full border border-line px-2.5 py-1 text-[12px] text-muted transition-colors hover:border-fg/40 hover:text-fg"
      >
        <Square className="size-3" aria-hidden />
        Stop
      </button>
    </li>
  )
}

function Rows({ items, now }: { items: RunningItem[]; now: number }) {
  return (
    <ul className="flex flex-col gap-1.5">
      {items.map((r) => (
        <Row key={r.id} item={r} now={now} />
      ))}
    </ul>
  )
}

export function RunningList({ compact = false, filter, emptyText }: { compact?: boolean; filter?: (r: RunningItem) => boolean; emptyText?: string }) {
  const all = useAttention((s) => s.running)
  const [grouped, setGrouped] = useState(false)
  const running = filter ? all.filter(filter) : all
  const now = useNow(running.length > 0)
  if (running.length === 0) return compact ? null : <p className="text-[14px] text-muted">{emptyText ?? 'Nothing running right now.'}</p>
  const toggle = running.length > 1 && (
    <button
      type="button"
      aria-pressed={grouped}
      onClick={() => setGrouped(!grouped)}
      className={`rounded-full px-2.5 py-0.5 text-[12px] transition-colors ${grouped ? 'bg-active text-fg' : 'text-muted hover:text-fg'}`}
    >
      {L.groupByStarter}
    </button>
  )
  return (
    <section aria-label={L.runningNow}>
      {(compact || toggle) && (
        <div className="mb-2 flex items-center justify-between gap-2">
          {compact ? <h2 className="text-[12.5px] font-semibold text-muted">{L.runningNow} · {running.length}</h2> : <span />}
          {toggle}
        </div>
      )}
      {grouped ? (
        <div className="flex flex-col gap-3">
          {groupByStarter(running).map((g) => (
            <section key={g.group} aria-label={g.label} data-testid="running-group">
              <h3 className="mb-1.5 text-[12px] font-semibold text-muted">{T.starterGroup(g.label, g.items.length)}</h3>
              <Rows items={g.items} now={now} />
            </section>
          ))}
        </div>
      ) : (
        <Rows items={running} now={now} />
      )}
    </section>
  )
}

/** T10a: «Live agents: 3 of 6», plus the chat turns in progress. */
export function LiveAgents() {
  const running = useAttention((s) => s.running)
  const max = useWork((s) => s.terminalSettings.maxLiveAgents ?? DEFAULT_MAX_LIVE_AGENTS)
  const agents = running.filter((r) => r.kind === 'terminal').length
  const chats = running.filter((r) => r.kind === 'chatTurn').length
  return (
    <p className="mb-4 text-[13px] text-muted" data-testid="live-agents">
      {T.liveAgents(agents, max)}
      {chats > 0 && ` · ${chats === 1 ? '1 chat turn in progress' : `${chats} chat turns in progress`}`}
    </p>
  )
}

/** T28a: `projectId` (from the area dot) shows only that area's items, with «Show all». */
export function RunningPage({ projectId }: { projectId?: string } = {}) {
  const error = useAttention((s) => s.error)
  const area = useApp((s) => (projectId ? s.boot?.projects.projects.find((p) => p.id.toUpperCase() === projectId.toUpperCase()) : undefined))
  const select = useApp((s) => s.select)
  const inArea = (r: RunningItem) => !!area && r.projectId?.toUpperCase() === area.id.toUpperCase()
  const n = useAttention((s) => (area ? s.running.filter(inArea).length : s.running.length))
  return (
    <div className="mx-auto w-full max-w-[var(--read)] px-10 py-12">
      <div className="flex items-baseline justify-between gap-3">
        <h1 className="text-[26px] leading-tight font-semibold tracking-tight">{area ? T.runningInArea(area.name) : L.running}</h1>
        {area && (
          <button type="button" data-testid="running-show-all" onClick={() => select({ kind: 'running' })} className="shrink-0 rounded-full px-2.5 py-0.5 text-[12.5px] text-muted hover:text-fg">
            {L.showAll}
          </button>
        )}
      </div>
      <p className="mt-2 mb-6 text-[14px] text-muted">{n === 0 ? 'Chat turns, agents in terminals and Sessions at work: here, with Stop.' : `${n} ${n === 1 ? 'thing is' : 'things are'} working right now.`}</p>
      {error && (
        <p role="alert" className="mb-4 rounded-xl border border-line bg-bubble px-4 py-2.5 text-[13px]">
          {error}
        </p>
      )}
      <LiveAgents />
      <RunningList filter={area ? inArea : undefined} />
    </div>
  )
}
