// «All bots (N)»: search, filters by group, project and state, pin to the rail, and the hint
// «idle for 3 weeks: archive?». Pause of all bots on top.

import { useDeferredValue, useMemo, useState } from 'react'
import { Pause, Pin, PinOff, Play, Plus, Search } from 'lucide-react'
import { useApp } from '../state/store'
import { useBotList, useBots } from '../state/bots'
import { EMPTY_FILTER, filterBots, groupsOf, isStale, stateLabel, type BotFilter, type BotStateFilter } from './model'
import { BotGlyph } from './BotIcon'
import { L, T } from '../ui/labels'

const STATES: { value: BotStateFilter; label: string }[] = [
  { value: 'all', label: 'All' },
  { value: 'active', label: 'Working' },
  { value: 'paused', label: 'Paused' },
  { value: 'stale', label: 'Idle for 3 weeks' },
  { value: 'archived', label: 'Archived' },
]

const field = 'rounded-lg border border-line bg-panel px-2 py-1 text-[13px] outline-none'

export function AllBots() {
  const bots = useBotList()
  const paused = useBots((s) => s.load?.paused ?? false)
  const warnings = useBots((s) => s.load?.warnings ?? [])
  const error = useBots((s) => s.error)
  const { setFlags, setPausedAll, setNewOpen } = useBots.getState()
  const projects = useApp((s) => s.boot?.projects.projects ?? [])
  const select = useApp((s) => s.select)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const [f, setF] = useState<BotFilter>(EMPTY_FILTER)
  const query = useDeferredValue(f.query)
  const now = useMemo(() => Date.now(), [])
  const list = useMemo(() => filterBots(bots, { ...f, query }, now), [bots, f, query, now])
  const groups = useMemo(() => groupsOf(bots), [bots])
  const total = bots.filter((b) => !b.config.archived).length

  return (
    <div className="mx-auto w-full max-w-[var(--read)] px-10 py-12">
      <div className="flex items-baseline gap-3">
        <h1 className="flex-1 text-[26px] leading-tight font-semibold tracking-tight">{T.allBotsCount(total)}</h1>
        <button
          type="button"
          disabled={!writable}
          onClick={() => void setPausedAll(!paused)}
          className="inline-flex items-center gap-1.5 rounded-full border border-line px-3 py-1 text-[12.5px] hover:bg-hover disabled:opacity-40"
          title="Stops the schedules and task handoffs of all bots (chats stay)"
        >
          {paused ? <Play className="size-3.5" aria-hidden /> : <Pause className="size-3.5" aria-hidden />}
          {paused ? 'Resume bots' : 'Pause bots'}
        </button>
        <button type="button" disabled={!writable} onClick={() => setNewOpen(true)} className="inline-flex items-center gap-1.5 rounded-full bg-accent px-3 py-1 text-[12.5px] text-on-accent disabled:opacity-40">
          <Plus className="size-3.5" aria-hidden /> {L.newBot}
        </button>
      </div>
      <p className="mt-2 mb-5 text-[14px] text-muted">
        {paused ? 'All bots are paused: no schedules and no task handoffs.' : 'The bar on the left keeps only the ones that are pinned, working or looking for you.'}
      </p>
      {[...warnings, ...(error ? [error] : [])].map((w) => (
        <p key={w} role="alert" className="mb-2 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px]">
          {w}
        </p>
      ))}
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <label className="flex min-w-[220px] flex-1 items-center gap-2 rounded-lg border border-line bg-panel px-2 py-1">
          <Search className="size-3.5 text-muted" aria-hidden />
          <input aria-label="Search bots" placeholder="Search by name, role, group" value={f.query} onChange={(e) => setF({ ...f, query: e.target.value })} className="w-full bg-transparent text-[13px] outline-none" />
        </label>
        <select aria-label="Group" value={f.group} onChange={(e) => setF({ ...f, group: e.target.value })} className={field}>
          <option value="">All groups</option>
          {groups.map((g) => (
            <option key={g} value={g}>
              {g}
            </option>
          ))}
        </select>
        <select aria-label="Project" value={f.project} onChange={(e) => setF({ ...f, project: e.target.value })} className={field}>
          <option value="">All projects</option>
          {projects.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
        <select aria-label="State" value={f.state} onChange={(e) => setF({ ...f, state: e.target.value as BotStateFilter })} className={field}>
          {STATES.map((s) => (
            <option key={s.value} value={s.value}>
              {s.label}
            </option>
          ))}
        </select>
      </div>
      {list.length === 0 ? (
        <p className="text-[14px] text-muted">{bots.length === 0 ? `No bots yet. Create one with “${L.newBot}”.` : 'No bots match these filters.'}</p>
      ) : (
        <ul className="divide-y divide-line rounded-xl border border-line bg-panel" data-testid="bot-list">
          {list.map((v) => {
            const c = v.config
            const stale = isStale(v, now)
            return (
              <li key={c.id} data-testid="bot-row" className="flex items-center gap-3 px-4 py-2.5">
                <button type="button" onClick={() => select({ kind: 'bot', id: c.id })} className="flex min-w-0 flex-1 items-center gap-3 text-left">
                  <BotGlyph symbol={c.symbol} color={c.color} size={30} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[14px] font-medium">{c.name}</span>
                    <span className="block truncate text-[12.5px] text-muted">
                      {[c.group, c.role].filter(Boolean).join(' · ') || 'No role'}
                    </span>
                  </span>
                  <span className="shrink-0 text-[12px] text-muted">{stateLabel(v)}</span>
                </button>
                {stale && (
                  <span className="flex shrink-0 items-center gap-1.5 text-[12px] text-muted" data-testid="stale-hint">
                    idle for 3 weeks: archive?
                    <button type="button" disabled={!writable} onClick={() => void setFlags(c.id, { archived: true })} className="rounded-full border border-line px-2 py-0.5 text-fg hover:bg-hover disabled:opacity-40">
                      Archive
                    </button>
                  </span>
                )}
                {c.archived ? (
                  <button type="button" disabled={!writable} onClick={() => void setFlags(c.id, { archived: false })} className="shrink-0 rounded-full border border-line px-2 py-0.5 text-[12px] hover:bg-hover disabled:opacity-40">
                    Restore
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={!writable}
                    aria-pressed={c.pinned}
                    aria-label={c.pinned ? `Unpin ${c.name} from the bar` : `Pin ${c.name} to the bar`}
                    title={c.pinned ? 'Unpin from the bar' : 'Pin to the bar'}
                    onClick={() => void setFlags(c.id, { pinned: !c.pinned })}
                    className={`grid size-7 shrink-0 place-items-center rounded-full hover:bg-hover disabled:opacity-40 ${c.pinned ? 'text-fg' : 'text-muted'}`}
                  >
                    {c.pinned ? <PinOff className="size-3.5" aria-hidden /> : <Pin className="size-3.5" aria-hidden />}
                  </button>
                )}
              </li>
            )
          })}
        </ul>
      )}
    </div>
  )
}
