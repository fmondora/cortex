// The Attention page: «Running now» on top, then the things waiting for you grouped by project or by
// bot (summary rows that open), actions in place; at the bottom «Not disturbing».

import { useEffect, useState } from 'react'
import { ChevronRight } from 'lucide-react'
import type { Attention, AttentionAction, Project, TriageItem } from '../ipc/types'
import { AreaMark } from '../shell/AreaMark'
import { useAttention } from '../state/attention'
import { useApp } from '../state/store'
import { ACTION_LABEL, disturbs, groupAttentions, headline, isQuiet, kindsLine, summaryLine, type AttentionGroup, type GroupBy } from './model'
import { openSource } from './navigate'
import { useBotList } from '../state/bots'
import { RunningList } from './RunningList'
import { L, P, T } from '../ui/labels'
import { useFiles } from '../state/files'
import { useWork } from '../state/work'

const when = (iso: string) => new Date(iso).toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })

function Card({ a }: { a: Attention }) {
  const resolve = useAttention((s) => s.resolve)
  const act = (action: AttentionAction) => {
    if (action === 'open') openSource(a.projectId, a.source, a.botId)
    // «Open» goes to the source: coming back on screen resolves it (or the approval). The others close here.
    if (action !== 'open' || a.kind === 'info') void resolve(a.id, action === 'open' ? 'ack' : action)
  }
  const actions = a.actions.includes('ack') ? a.actions : [...a.actions, 'ack' as const]
  return (
    <li data-testid="attention-card" className="rounded-xl border border-line bg-panel px-4 py-3">
      <div className="flex items-start gap-2">
        {a.urgent && (
          <span className="mt-0.5 shrink-0 rounded-full bg-[var(--del-fg)] px-1.5 text-[10px] leading-4 font-semibold text-white uppercase" title="Urgent">
            urgent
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

function GroupRow({ g, open, onToggle, area }: { g: AttentionGroup; open: boolean; onToggle(): void; area?: Project }) {
  return (
    <li>
      <button type="button" aria-expanded={open} onClick={onToggle} data-testid="attention-group" className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-hover">
        <ChevronRight aria-hidden className={`size-4 shrink-0 text-muted transition-transform duration-150 ${open ? 'rotate-90' : ''}`} />
        {/* T22c: a group of an area carries its mark. */}
        {area && <AreaMark area={area} size={20} />}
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

/** T20b: «Open» a triage note: its area, the Knowledge pane, the note. */
function openNote(t: TriageItem) {
  const app = useApp.getState()
  const pid = app.boot?.projects.projects.find((p) => p.id.toUpperCase() === t.projectId.toUpperCase())?.id
  if (!pid) return
  app.select({ kind: 'project', id: pid })
  useWork.getState().setPane(pid, 'files')
  useFiles.getState().openFile(pid, t.path)
}

/** T20b: «To triage»: notes tagged #triage, per area, with Open and Mark handled. */
function TriageSection({ items }: { items: TriageItem[] }) {
  const markHandled = useAttention((s) => s.markHandled)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const open = items.filter((t) => !t.handled)
  const handled = items.filter((t) => t.handled)
  const areas = [...new Set(items.map((t) => t.areaName))]
  if (items.length === 0) return null
  return (
    <section aria-label={L.toTriage} data-testid="triage-section" className="mt-10">
      <h2 className="text-[12.5px] font-semibold text-muted">{T.triageCount(open.length)}</h2>
      <p className="mt-1 mb-3 text-[12.5px] text-muted">{P.triageIntro}</p>
      {areas.map((area) => (
        <div key={area} className="mb-4">
          <h3 className="mb-1.5 text-[13px] font-medium">{area}</h3>
          <ul className="flex flex-col gap-1.5">
            {[...open, ...handled]
              .filter((t) => t.areaName === area)
              .map((t) => (
                <li key={t.key} data-testid="triage-item" className={`flex items-center gap-2 rounded-xl border border-line bg-panel px-4 py-2 ${t.handled ? 'opacity-60' : ''}`}>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[13.5px]">{t.title}</span>
                    <span className="block truncate text-[11.5px] text-muted">
                      {t.areaName} · {t.path}
                    </span>
                  </span>
                  <time className="shrink-0 text-[11.5px] text-muted" dateTime={t.date}>
                    {when(t.date)}
                  </time>
                  <button type="button" onClick={() => openNote(t)} className="rounded-full border border-line px-3 py-0.5 text-[12.5px] text-muted hover:border-fg/40 hover:text-fg">
                    {L.open}
                  </button>
                  {t.handled ? (
                    <span className="shrink-0 text-[12px] text-muted">{T.handledBy(t.handledBy ?? 'you')}</span>
                  ) : (
                    <button type="button" disabled={!writable} onClick={() => void markHandled(t.key)} className="rounded-full bg-accent px-3 py-0.5 text-[12.5px] text-on-accent hover:opacity-90 disabled:opacity-40">
                      {L.markHandled}
                    </button>
                  )}
                </li>
              ))}
          </ul>
        </div>
      ))}
    </section>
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
  const triage = useAttention((s) => s.triage)
  const api = useAttention((s) => s.api)
  useEffect(() => void useAttention.getState().loadTriage(), [api])
  const loud = all.filter(disturbs)
  const quiet = all.filter(isQuiet)
  const groups = groupAttentions(loud, by, projects, bots.map((b) => ({ id: b.config.id, name: b.config.name })))
  // With few groups they open by themselves; with many they stay summary rows.
  const openByDefault = groups.length <= 2

  return (
    <div className="mx-auto w-full max-w-[var(--read)] px-10 py-12">
      <h1 className="text-[26px] leading-tight font-semibold tracking-tight">{L.attention}</h1>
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
            <h2 className="text-[12.5px] font-semibold text-muted">Waiting for you</h2>
            <div role="radiogroup" aria-label="Group" className="flex rounded-full bg-hover p-0.5">
              {(['project', 'bot'] as const).map((v) => (
                <button
                  key={v}
                  type="button"
                  role="radio"
                  aria-checked={by === v}
                  onClick={() => setBy(v)}
                  className={`rounded-full px-3 py-0.5 text-[12px] ${by === v ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
                >
                  {v === 'project' ? L.byArea : 'By bot'}
                </button>
              ))}
            </div>
          </div>
          <ul aria-label="Attention by group" className="flex flex-col gap-0.5">
            {groups.map((g) => {
              const key = `${by}:${g.key}`
              const open = closed[key] === undefined ? openByDefault : !closed[key]
              const area = by === 'project' ? projects.find((p) => p.id.toUpperCase() === g.key) : undefined
              return <GroupRow key={key} g={g} area={area} open={open} onToggle={() => setClosed({ ...closed, [key]: open })} />
            })}
          </ul>
        </>
      )}

      <TriageSection items={triage} />

      {quiet.length > 0 && (
        <section aria-label="Not disturbing" className="mt-10 border-t border-line pt-4">
          <h2 className="mb-2 text-[12.5px] font-semibold text-muted">Not disturbing · {quiet.length}</h2>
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
