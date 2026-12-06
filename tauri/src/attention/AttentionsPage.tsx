// La pagina Attenzioni: in testa «In esecuzione ora», poi le cose che aspettano te raggruppate per
// progetto o per bot (righe di riepilogo che si aprono), azioni sul posto; in fondo «Non disturbano».

import { useState } from 'react'
import { ChevronRight } from 'lucide-react'
import type { Attention, AttentionAction } from '../ipc/types'
import { useAttention } from '../state/attention'
import { useApp } from '../state/store'
import { ACTION_LABEL, disturbs, groupAttentions, headline, isQuiet, kindsLine, summaryLine, type AttentionGroup, type GroupBy } from './model'
import { openSource } from './navigate'
import { useBotList } from '../state/bots'
import { RunningList } from './RunningList'

const when = (iso: string) => new Date(iso).toLocaleString('it-IT', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })

function Card({ a }: { a: Attention }) {
  const resolve = useAttention((s) => s.resolve)
  const act = (action: AttentionAction) => {
    if (action === 'open') openSource(a.projectId, a.source, a.botId)
    // «Apri» porta alla sorgente: la risolve tornare a schermo (o l'approvazione). Le altre chiudono qui.
    if (action !== 'open' || a.kind === 'info') void resolve(a.id, action === 'open' ? 'ack' : action)
  }
  const actions = a.actions.includes('ack') ? a.actions : [...a.actions, 'ack' as const]
  return (
    <li data-testid="attention-card" className="rounded-xl border border-line bg-panel px-4 py-3">
      <div className="flex items-start gap-2">
        {a.urgent && (
          <span className="mt-0.5 shrink-0 rounded-full bg-[var(--del-fg)] px-1.5 text-[10px] leading-4 font-semibold text-white uppercase" title="Urgente">
            urgente
          </span>
        )}
        <p className="min-w-0 flex-1 text-[14px] leading-5 font-medium">{a.title}</p>
        <time className="shrink-0 text-[11.5px] text-muted" dateTime={a.createdAt}>
          {when(a.createdAt)}
        </time>
      </div>
      {a.detail && <p className="mt-1 text-[13px] leading-5 text-muted">{a.detail}</p>}
      <div className="mt-2.5 flex flex-wrap gap-1.5">
        {actions.map((x, i) => (
          <button
            key={x}
            type="button"
            onClick={() => act(x)}
            className={`rounded-full px-3 py-0.5 text-[12.5px] transition-colors ${
              i === 0 && x !== 'ack' ? 'bg-accent text-on-accent hover:opacity-90' : 'border border-line text-muted hover:border-fg/40 hover:text-fg'
            }`}
          >
            {ACTION_LABEL[x]}
          </button>
        ))}
      </div>
    </li>
  )
}

function GroupRow({ g, open, onToggle }: { g: AttentionGroup; open: boolean; onToggle(): void }) {
  return (
    <li>
      <button type="button" aria-expanded={open} onClick={onToggle} data-testid="attention-group" className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-hover">
        <ChevronRight aria-hidden className={`size-4 shrink-0 text-muted transition-transform duration-150 ${open ? 'rotate-90' : ''}`} />
        <span className="text-[14px] font-medium">{summaryLine(g)}</span>
        {!open && <span className="min-w-0 truncate text-[12.5px] text-muted">{kindsLine(g.items)}</span>}
      </button>
      {open && (
        <ul className="mt-1.5 mb-3 ml-6 flex flex-col gap-2">
          {g.items.map((a) => (
            <Card key={a.id} a={a} />
          ))}
        </ul>
      )}
    </li>
  )
}

export function AttentionsPage() {
  const all = useAttention((s) => s.attentions)
  const warning = useAttention((s) => s.warning)
  const error = useAttention((s) => s.error)
  const projects = useApp((s) => s.boot?.projects.projects ?? [])
  const bots = useBotList()
  const [by, setBy] = useState<GroupBy>('project')
  const [closed, setClosed] = useState<Record<string, boolean>>({})
  const loud = all.filter(disturbs)
  const quiet = all.filter(isQuiet)
  const groups = groupAttentions(loud, by, projects, bots.map((b) => ({ id: b.config.id, name: b.config.name })))
  // Con pochi gruppi si aprono da soli; con molti restano righe di riepilogo.
  const openByDefault = groups.length <= 2

  return (
    <div className="mx-auto w-full max-w-[var(--read)] px-10 py-12">
      <h1 className="text-[26px] leading-tight font-semibold tracking-tight">Attenzioni</h1>
      <p className="mt-2 mb-6 text-[14px] text-muted">{headline(loud)}</p>
      {[warning, error].filter(Boolean).map((w) => (
        <p key={w} role="alert" className="mb-4 rounded-xl border border-line bg-bubble px-4 py-2.5 text-[13px]">
          {w}
        </p>
      ))}

      <div className="mb-8">
        <RunningList compact />
      </div>

      {loud.length > 0 && (
        <>
          <div className="mb-3 flex items-center justify-between">
            <h2 className="text-[11px] font-semibold tracking-[0.1em] text-muted uppercase">Aspettano te</h2>
            <div role="radiogroup" aria-label="Raggruppa" className="flex rounded-full bg-hover p-0.5">
              {(['project', 'bot'] as const).map((v) => (
                <button
                  key={v}
                  type="button"
                  role="radio"
                  aria-checked={by === v}
                  onClick={() => setBy(v)}
                  className={`rounded-full px-3 py-0.5 text-[12px] ${by === v ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
                >
                  {v === 'project' ? 'Per progetto' : 'Per bot'}
                </button>
              ))}
            </div>
          </div>
          <ul aria-label="Attenzioni per gruppo" className="flex flex-col gap-0.5">
            {groups.map((g) => {
              const key = `${by}:${g.key}`
              const open = closed[key] === undefined ? openByDefault : !closed[key]
              return <GroupRow key={key} g={g} open={open} onToggle={() => setClosed({ ...closed, [key]: open })} />
            })}
          </ul>
        </>
      )}

      {quiet.length > 0 && (
        <section aria-label="Non disturbano" className="mt-10 border-t border-line pt-4">
          <h2 className="mb-2 text-[11px] font-semibold tracking-[0.1em] text-muted uppercase">Non disturbano · {quiet.length}</h2>
          <ul className="flex flex-col gap-2 opacity-80">
            {quiet.map((a) => (
              <Card key={a.id} a={a} />
            ))}
          </ul>
        </section>
      )}
    </div>
  )
}
