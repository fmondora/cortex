// «Tutti i bot (N)»: cerca, filtri per gruppo, progetto e stato, fissa in barra 1, e il
// suggerimento «inattivo da 3 settimane: archiviare?». Pausa di tutti i bot in testa.

import { useDeferredValue, useMemo, useState } from 'react'
import { Pause, Pin, PinOff, Play, Plus, Search } from 'lucide-react'
import { useApp } from '../state/store'
import { useBotList, useBots } from '../state/bots'
import { EMPTY_FILTER, filterBots, groupsOf, isStale, stateLabel, type BotFilter, type BotStateFilter } from './model'
import { BotGlyph } from './BotIcon'
import { T } from '../ui/labels'

const STATES: { value: BotStateFilter; label: string }[] = [
  { value: 'all', label: 'Tutti' },
  { value: 'active', label: 'Al lavoro' },
  { value: 'paused', label: 'In pausa' },
  { value: 'stale', label: 'Inattivi da 3 settimane' },
  { value: 'archived', label: 'Archiviati' },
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
          title="Ferma gli orari e i passaggi di compito di tutti i bot (le chat restano)"
        >
          {paused ? <Play className="size-3.5" aria-hidden /> : <Pause className="size-3.5" aria-hidden />}
          {paused ? 'Riprendi i bot' : 'Pausa bot'}
        </button>
        <button type="button" disabled={!writable} onClick={() => setNewOpen(true)} className="inline-flex items-center gap-1.5 rounded-full bg-accent px-3 py-1 text-[12.5px] text-on-accent disabled:opacity-40">
          <Plus className="size-3.5" aria-hidden /> Nuovo bot
        </button>
      </div>
      <p className="mt-2 mb-5 text-[14px] text-muted">
        {paused ? 'Tutti i bot sono in pausa: niente orari né passaggi di compito.' : 'In barra a sinistra restano solo quelli fissati, al lavoro o che cercano te.'}
      </p>
      {[...warnings, ...(error ? [error] : [])].map((w) => (
        <p key={w} role="alert" className="mb-2 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px]">
          {w}
        </p>
      ))}
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <label className="flex min-w-[220px] flex-1 items-center gap-2 rounded-lg border border-line bg-panel px-2 py-1">
          <Search className="size-3.5 text-muted" aria-hidden />
          <input aria-label="Cerca bot" placeholder="Cerca per nome, ruolo, gruppo" value={f.query} onChange={(e) => setF({ ...f, query: e.target.value })} className="w-full bg-transparent text-[13px] outline-none" />
        </label>
        <select aria-label="Gruppo" value={f.group} onChange={(e) => setF({ ...f, group: e.target.value })} className={field}>
          <option value="">Tutti i gruppi</option>
          {groups.map((g) => (
            <option key={g} value={g}>
              {g}
            </option>
          ))}
        </select>
        <select aria-label="Progetto" value={f.project} onChange={(e) => setF({ ...f, project: e.target.value })} className={field}>
          <option value="">Tutti i progetti</option>
          {projects.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
        <select aria-label="Stato" value={f.state} onChange={(e) => setF({ ...f, state: e.target.value as BotStateFilter })} className={field}>
          {STATES.map((s) => (
            <option key={s.value} value={s.value}>
              {s.label}
            </option>
          ))}
        </select>
      </div>
      {list.length === 0 ? (
        <p className="text-[14px] text-muted">{bots.length === 0 ? 'Nessun bot, ancora. Creane uno con «Nuovo bot».' : 'Nessun bot con questi filtri.'}</p>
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
                      {[c.group, c.role].filter(Boolean).join(' · ') || 'Senza ruolo'}
                    </span>
                  </span>
                  <span className="shrink-0 text-[12px] text-muted">{stateLabel(v)}</span>
                </button>
                {stale && (
                  <span className="flex shrink-0 items-center gap-1.5 text-[12px] text-muted" data-testid="stale-hint">
                    inattivo da 3 settimane: archiviare?
                    <button type="button" disabled={!writable} onClick={() => void setFlags(c.id, { archived: true })} className="rounded-full border border-line px-2 py-0.5 text-fg hover:bg-hover disabled:opacity-40">
                      Archivia
                    </button>
                  </span>
                )}
                {c.archived ? (
                  <button type="button" disabled={!writable} onClick={() => void setFlags(c.id, { archived: false })} className="shrink-0 rounded-full border border-line px-2 py-0.5 text-[12px] hover:bg-hover disabled:opacity-40">
                    Ripristina
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={!writable}
                    aria-pressed={c.pinned}
                    aria-label={c.pinned ? `Togli ${c.name} dalla barra` : `Fissa ${c.name} in barra`}
                    title={c.pinned ? 'Togli dalla barra' : 'Fissa in barra'}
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
