import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { RunningBanner } from './Agentic'
import {
  Bot as BotIcon,
  Brain,
  DoorOpen,
  Check,
  ChevronRight,
  CircleDashed,
  GitPullRequestArrow,
  Lightbulb,
  Lock,
  MessageCircleQuestion,
  Undo2,
  X,
} from 'lucide-react'
import * as D from '../data'
import { BotGlyph } from './Bots'
import { notifyLabel } from './BotSpace'
import { loudness, useStore, type Attention, type AttentionKind } from '../store'
import { Markdown } from './Markdown'
import { TerminalMock } from './TerminalMock'
import { Collapse, PageHeader, RunningDot, Segmented } from './ui'
import { TemplateFrame, useThemeFor } from '../themes/ThemeUI'

/* ---------- Nota (un file .md) ---------- */

/** L'editor arioso delle note. `left` e `actions` arrivano dalla vista File (breadcrumb, split). */
export function NoteView({ noteId, left, actions }: { noteId: string; left?: ReactNode; actions?: ReactNode }) {
  const s = useStore()
  const note = s.notes.find((n) => n.id === noteId)
  // Una nota appena nata da template si apre già in Modifica.
  const [mode, setMode] = useState<'read' | 'edit'>(() => (s.freshNote === noteId ? 'edit' : 'read'))
  const r = useThemeFor(note?.project)
  const bot = note ? s.bots.find((b) => D.botKey(b.id) === note.project) : undefined
  const taRef = useRef<HTMLTextAreaElement>(null)

  useLayoutEffect(() => {
    const t = taRef.current
    if (!t) return
    t.style.height = '0px'
    t.style.height = `${t.scrollHeight}px`
  }, [note?.body, mode])

  if (!note) return null
  return (
    <div className="flex h-full flex-col">
      <PageHeader
        left={
          left ?? (
            <>
              {note.project} <span className="px-1 opacity-60">/</span> note
            </>
          )
        }
        right={
          <div className="flex items-center gap-1.5">
            {actions}
            <Segmented<'read' | 'edit'>
              label="Modalità della nota"
              size="sm"
              value={mode}
              onChange={setMode}
              options={[
                { value: 'read', label: 'Lettura' },
                { value: 'edit', label: 'Modifica' },
              ]}
            />
          </div>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <article>
          <TemplateFrame template={note.template} mode={r.mode} space={bot?.name ?? note.project} title={note.title}>
          {mode === 'read' ? (
            <div className="md md-note view-enter">
              {/* Nella copertina il titolo sta sulla lastra: qui non si ripete. */}
              <Markdown text={note.template === 'ts-copertina' ? note.body.replace(/^#\s+.*\n+/, '') : note.body} />
            </div>
          ) : (
            <textarea
              ref={taRef}
              value={note.body}
              aria-label={`Testo della nota ${note.title}`}
              onChange={(e) => s.updateNote(note.id, e.target.value)}
              spellCheck
              className="view-enter block w-full resize-none overflow-hidden bg-transparent font-mono text-[15px] leading-[1.8] focus:outline-none"
            />
          )}
          </TemplateFrame>
        </article>
      </div>
    </div>
  )
}

/* ---------- Lavoro ---------- */

const STATUS: Record<D.JobStatus, { label: string; cls: string }> = {
  running: { label: 'in corso', cls: 'bg-[color-mix(in_oklab,var(--run)_14%,transparent)] text-fg' },
  ready: { label: 'da rivedere', cls: 'bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] text-fg' },
  approved: { label: 'approvato', cls: 'bg-[var(--add-bg)] text-[var(--add-fg)]' },
  discarded: { label: 'scartato', cls: 'bg-[var(--del-bg)] text-[var(--del-fg)]' },
}

export function JobView({ jobId }: { jobId: string }) {
  const s = useStore()
  const job = s.jobs.find((j) => j.id === jobId)
  if (!job) return null
  const st = STATUS[job.status]

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        left={
          <>
            {job.project} <span className="px-1 opacity-60">/</span> lavori
          </>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[760px] px-8 pt-10 pb-24">
          <div className="flex items-center gap-3 text-[13px] text-muted">
            <span className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[12.5px] font-medium ${st.cls}`}>
              {job.status === 'running' && <RunningDot label="" />}
              {st.label}
            </span>
            {job.when}
            {job.by && <span>· aperto da {job.by}</span>}
          </div>
          <h1 className="mt-4 text-[28px] leading-tight font-semibold tracking-tight">{job.title}</h1>
          <p className="mt-3 text-[16px] leading-7 text-muted">{job.summary}</p>

          {job.steps && (
            <ol className="mt-10 space-y-3">
              {job.steps.map((step, i) => {
                const current = !step.done && (i === 0 || job.steps![i - 1].done)
                return (
                  <li key={i} className={`flex items-center gap-3 text-[15px] ${step.done || current ? '' : 'text-muted'}`}>
                    {step.done ? (
                      <Check className="size-4 text-[var(--run)]" aria-label="fatto" />
                    ) : current ? (
                      <CircleDashed className="size-4 animate-spin text-[var(--run)] [animation-duration:2.4s]" aria-label="in corso" />
                    ) : (
                      <span className="mx-[5px] size-1.5 rounded-full bg-muted/50" aria-label="da fare" />
                    )}
                    {step.label}
                  </li>
                )
              })}
            </ol>
          )}

          {job.diff && (
            <div className="mt-10 space-y-6">
              {job.diff.map((f) => (
                <DiffCard key={f.path} file={f} />
              ))}
            </div>
          )}

          {job.diff && (
            <div className="mt-8 flex min-h-11 items-center justify-end gap-3">
              {job.status === 'ready' ? (
                <>
                  <button
                    type="button"
                    onClick={() => s.setJobStatus(job.id, 'discarded')}
                    className="flex items-center gap-1.5 rounded-full px-4 py-2 text-[14.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
                  >
                    <X className="size-4" aria-hidden /> Scarta
                  </button>
                  <button
                    type="button"
                    onClick={() => s.setJobStatus(job.id, 'approved')}
                    className="flex items-center gap-1.5 rounded-full bg-accent px-5 py-2 text-[14.5px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98]"
                  >
                    <Check className="size-4" aria-hidden /> Approva
                  </button>
                </>
              ) : (
                <div className="view-enter flex items-center gap-3 text-[14.5px] text-muted" role="status">
                  {job.status === 'approved' ? 'Approvato: le modifiche sono nel worktree finto.' : 'Scartato: nessun file è stato toccato.'}
                  <button
                    type="button"
                    onClick={() => s.setJobStatus(job.id, 'ready')}
                    className="flex items-center gap-1 rounded-full px-3 py-1.5 text-fg transition-colors duration-150 hover:bg-hover"
                  >
                    <Undo2 className="size-3.5" aria-hidden /> Annulla
                  </button>
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

function DiffCard({ file }: { file: D.DiffFile }) {
  let o = file.oldStart
  let n = file.newStart
  const rows = file.lines.map(([kind, text]) => {
    const row = { kind, text, o: kind === 'add' ? '' : String(o), n: kind === 'del' ? '' : String(n) }
    if (kind !== 'add') o++
    if (kind !== 'del') n++
    return row
  })
  const adds = file.lines.filter((l) => l[0] === 'add').length
  const dels = file.lines.filter((l) => l[0] === 'del').length
  return (
    <section className="overflow-hidden rounded-2xl border border-line bg-panel">
      <header className="flex items-center justify-between px-4 py-2.5 text-[13px]">
        <span className="font-mono">{file.path}</span>
        <span className="text-muted">
          <span className="text-[var(--add-fg)]">+{adds}</span> <span className="text-[var(--del-fg)]">−{dels}</span>
        </span>
      </header>
      <div className="overflow-x-auto border-t border-line py-1.5 font-mono text-[13px] leading-[1.75]">
        {rows.map((r, i) => (
          <div
            key={i}
            className={`grid grid-cols-[2.75rem_2.75rem_1.25rem_1fr] ${
              r.kind === 'add' ? 'bg-[var(--add-bg)] text-[var(--add-fg)]' : r.kind === 'del' ? 'bg-[var(--del-bg)] text-[var(--del-fg)]' : ''
            }`}
          >
            <span className="pr-2 text-right text-muted/70 select-none">{r.o}</span>
            <span className="pr-2 text-right text-muted/70 select-none">{r.n}</span>
            <span className="select-none" aria-hidden>
              {r.kind === 'add' ? '+' : r.kind === 'del' ? '−' : ''}
            </span>
            <span className="pr-4 whitespace-pre">
              {r.kind !== 'ctx' && <span className="sr-only">{r.kind === 'add' ? 'aggiunta: ' : 'rimossa: '}</span>}
              {r.text || ' '}
            </span>
          </div>
        ))}
      </div>
    </section>
  )
}

/* ---------- Attenzioni ---------- */

const ATT_ICON: Record<AttentionKind, typeof BotIcon> = {
  job: GitPullRequestArrow,
  bot: MessageCircleQuestion,
  proposal: Lightbulb,
  signal: Lock,
  result: GitPullRequestArrow,
  memory: Brain,
  gate: DoorOpen,
}

type GroupBy = 'bot' | 'project'
type AttGroup = { key: string; label: string; items: Attention[]; urgent: number; bot?: D.Bot }

const KIND_WORD: Record<AttentionKind, [string, string]> = {
  proposal: ['da approvare', 'da approvare'],
  signal: ['segnalazione', 'segnalazioni'],
  result: ['lavoro aperto', 'lavori aperti'],
  job: ['lavoro da rivedere', 'lavori da rivedere'],
  bot: ['domanda in chat', 'domande in chat'],
  memory: ['ricordo da approvare', 'ricordi da approvare'],
  gate: ['cancello da decidere', 'cancelli da decidere'],
}

function kindsLine(items: Attention[]) {
  const n = new Map<AttentionKind, number>()
  for (const a of items) n.set(a.kind, (n.get(a.kind) ?? 0) + 1)
  return [...n.entries()].map(([k, c]) => `${c} ${KIND_WORD[k][c === 1 ? 0 : 1]}`).join(' · ')
}

const summary = (label: string, g: { items: Attention[]; urgent: number }) =>
  `${label}: ${g.items.length}${g.urgent ? `, ${g.urgent} urgent${g.urgent === 1 ? 'e' : 'i'}` : ''}`

function groupAtt(items: Attention[], by: GroupBy, bots: D.Bot[], projects: { id: string; name: string }[]): AttGroup[] {
  const m = new Map<string, Attention[]>()
  for (const a of items) {
    const k = (by === 'bot' ? a.botId : a.project) ?? '_'
    m.set(k, [...(m.get(k) ?? []), a])
  }
  return [...m.entries()]
    .map(([key, list]) => {
      const bot = by === 'bot' ? bots.find((b) => b.id === key) : undefined
      const label =
        key === '_' ? (by === 'bot' ? 'Senza bot' : 'Nessun progetto') : by === 'bot' ? (bot?.name ?? key) : (projects.find((p) => p.id === key)?.name ?? key)
      const sorted = [...list].sort((a, b) => Number(!!b.urgent) - Number(!!a.urgent) || (b.at ?? 0) - (a.at ?? 0))
      return { key, label, items: sorted, urgent: list.filter((a) => a.urgent).length, bot }
    })
    .sort((a, b) => b.urgent - a.urgent || b.items.length - a.items.length)
}

export function AttentionView() {
  const s = useStore()
  const [by, setBy] = useState<GroupBy>('bot')
  // Aperte per scelta tua; altrimenti si aprono da sole le righe con qualcosa di urgente.
  const [open, setOpen] = useState<Record<string, boolean>>({})
  const loud = s.attentions.filter((a) => loudness(a, s.bots) === 'loud')
  const quiet = s.attentions.filter((a) => loudness(a, s.bots) === 'quiet')
  const digest = s.attentions.filter((a) => loudness(a, s.bots) === 'digest')
  const groups = groupAtt(loud, by, s.bots, s.projects)
  const urgent = loud.filter((a) => a.urgent).length
  const isOpen = (k: string, g: { urgent: number }) => open[k] ?? g.urgent > 0
  const toggle = (k: string, g: { urgent: number }) => setOpen((o) => ({ ...o, [k]: !isOpen(k, g) }))

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        center={
          <Segmented<GroupBy>
            label="Raggruppa le Attenzioni"
            size="sm"
            value={by}
            onChange={(v) => {
              setBy(v)
              setOpen({})
            }}
            options={[
              { value: 'bot', label: 'Per bot' },
              { value: 'project', label: 'Per progetto' },
            ]}
          />
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[760px] px-8 pt-8 pb-24">
          <h1 className="text-[28px] font-semibold tracking-tight">Attenzioni</h1>
          <p className="mt-2 text-[16px] leading-7 text-muted">
            {loud.length === 0
              ? 'Le cose che aspettano te. Il resto può aspettare.'
              : `${loud.length} cose aspettano te${urgent ? `, ${urgent} urgent${urgent === 1 ? 'e' : 'i'}` : ''}. Raggruppate ${by === 'bot' ? 'per bot' : 'per progetto'}: apri una riga per vederle.`}
          </p>
          <RunningBanner />
          {loud.length === 0 ? (
            <div className="view-enter mt-12 text-center">
              <p className="text-[18px] font-medium">Tutto tranquillo.</p>
              <p className="mt-1 text-muted">Niente da rivedere, nessuno in attesa.</p>
            </div>
          ) : (
            <ul key={by} className="view-enter mt-8 space-y-2.5">
              {groups.map((g) => (
                <AttGroupRow
                  key={g.key}
                  title={summary(g.label, g)}
                  sub={kindsLine(g.items)}
                  open={isOpen(g.key, g)}
                  onToggle={() => toggle(g.key, g)}
                  glyph={
                    by === 'bot' ? (
                      g.bot ? (
                        <BotGlyph icon={g.bot.icon} color={g.bot.color} size="sm" round />
                      ) : (
                        <span className="grid size-9 place-items-center rounded-full bg-hover">
                          <GitPullRequestArrow className="size-4 text-muted" aria-hidden />
                        </span>
                      )
                    ) : (
                      <span className="grid size-9 place-items-center rounded-xl bg-hover text-[13px] font-semibold">{g.key === '_' ? '·' : g.label.slice(0, 2).replace(/^./, (c) => c.toUpperCase())}</span>
                    )
                  }
                  urgent={g.urgent > 0}
                  items={g.items}
                  showBot={by === 'project'}
                  settingsOf={g.bot}
                />
              ))}
            </ul>
          )}

          {(digest.length > 0 || quiet.length > 0) && (
            <section aria-label="Riepiloghi e silenziate" className="mt-12">
              <h2 className="mb-1 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Non disturbano</h2>
              <p className="mb-4 text-[13.5px] leading-6 text-muted">
                Bot con «Quanto può disturbarti» su riepilogo giornaliero o solo urgenti. Non contano nel badge.
              </p>
              <ul className="space-y-2.5">
                {groupAtt(digest, 'bot', s.bots, s.projects).map((g) => (
                  <AttGroupRow
                    key={`d:${g.key}`}
                    quiet
                    title={`${g.label}: ${g.items.length} ${g.items.length === 1 ? 'novità' : 'novità'} oggi`}
                    sub="riepilogo giornaliero · una riga sola, da aprire quando vuoi"
                    open={!!open[`d:${g.key}`]}
                    onToggle={() => setOpen((o) => ({ ...o, [`d:${g.key}`]: !o[`d:${g.key}`] }))}
                    glyph={g.bot ? <BotGlyph icon={g.bot.icon} color={g.bot.color} size="sm" round /> : null}
                    items={g.items}
                    settingsOf={g.bot}
                  />
                ))}
                {groupAtt(quiet, 'bot', s.bots, s.projects).map((g) => (
                  <AttGroupRow
                    key={`q:${g.key}`}
                    quiet
                    title={`${g.label}: ${g.items.length} non urgent${g.items.length === 1 ? 'e' : 'i'}, silenziat${g.items.length === 1 ? 'a' : 'e'}`}
                    sub="solo urgenti · le urgenti salgono in cima da sole"
                    open={!!open[`q:${g.key}`]}
                    onToggle={() => setOpen((o) => ({ ...o, [`q:${g.key}`]: !o[`q:${g.key}`] }))}
                    glyph={g.bot ? <BotGlyph icon={g.bot.icon} color={g.bot.color} size="sm" round /> : null}
                    items={g.items}
                    settingsOf={g.bot}
                  />
                ))}
              </ul>
            </section>
          )}
        </div>
      </div>
    </div>
  )
}

function AttGroupRow({
  title,
  sub,
  open,
  onToggle,
  glyph,
  items,
  urgent,
  quiet,
  showBot,
  settingsOf,
}: {
  title: string
  sub: string
  open: boolean
  onToggle(): void
  glyph: ReactNode
  items: Attention[]
  urgent?: boolean
  quiet?: boolean
  showBot?: boolean
  settingsOf?: D.Bot
}) {
  const s = useStore()
  return (
    <li className="item-enter">
      <div className={`flex items-center gap-1 rounded-2xl border border-line transition-shadow duration-150 ${quiet ? 'border-dashed' : 'bg-panel hover:shadow-sm'}`}>
        <button type="button" aria-expanded={open} onClick={onToggle} className="flex min-w-0 flex-1 items-center gap-3.5 px-4 py-3 text-left">
          <ChevronRight className={`size-4 shrink-0 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden />
          {glyph}
          <span className="min-w-0 flex-1">
            <span className={`flex items-center gap-2 text-[15.5px] ${quiet ? 'text-muted' : 'font-medium'}`}>
              {title}
              {urgent && <span className="size-1.5 rounded-full bg-[var(--del-fg)]" aria-hidden />}
            </span>
            <span className="block truncate text-[13px] text-muted">{sub}</span>
          </span>
        </button>
        {settingsOf && (
          <button
            type="button"
            onClick={() => s.go({ kind: 'file', project: D.botKey(settingsOf.id), path: 'bot.json' })}
            title={`Quanto può disturbarti ${settingsOf.name}: si cambia nelle Impostazioni bot`}
            className="mr-2 shrink-0 rounded-full px-3 py-1 text-[12.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            disturbo: {notifyLabel(settingsOf.notify).toLowerCase()}
          </button>
        )}
      </div>
      <Collapse open={open}>
        <ul className="space-y-2.5 pt-2.5 pl-6">
          {items.map((a) => (
            <AttentionCard key={a.id} a={a} showBot={showBot} />
          ))}
        </ul>
      </Collapse>
    </li>
  )
}

function AttentionCard({ a, showBot }: { a: Attention; showBot?: boolean }) {
  const s = useStore()
  const Icon = ATT_ICON[a.kind]
  const actionable = a.kind === 'proposal' || a.kind === 'signal' || a.kind === 'result' || a.kind === 'memory' || a.kind === 'gate'
  const bot = s.bots.find((b) => b.id === a.botId)
  const body = (
    <>
      <span className="flex flex-wrap items-center gap-2 text-[15.5px] font-medium">
        {a.title}
        {a.urgent && <span className="rounded-full bg-[var(--del-bg)] px-2 py-px text-[11.5px] font-medium text-[var(--del-fg)]">urgente</span>}
      </span>
      <span className={`mt-0.5 text-[14px] leading-6 text-muted ${actionable ? 'line-clamp-2' : 'block truncate'}`}>
        {a.project ? `${a.project} · ` : ''}
        {a.detail}
      </span>
      {actionable && bot && a.at && (
        <span className="mt-1 block text-[12.5px] text-muted/80">
          {showBot ? `da ${bot.name} · ` : ''}
          {D.clock(a.at)}
          {a.kind === 'proposal' && a.project && !bot.enabled[a.project] && ' · permesso revocato: puoi solo scartarla'}
        </span>
      )}
    </>
  )
  const iconEl = (
    <span className={`grid size-10 shrink-0 place-items-center rounded-full ${a.kind === 'signal' ? 'bg-[var(--del-bg)]' : 'bg-hover'}`}>
      <Icon className={`size-[18px] ${a.kind === 'signal' ? 'text-[var(--del-fg)]' : 'text-accent'}`} aria-hidden />
    </span>
  )

  if (!actionable)
    return (
      <li className="item-enter">
        <button
          type="button"
          onClick={() => s.go(a.target)}
          className="group flex w-full items-center gap-4 rounded-2xl border border-line bg-panel px-5 py-4 text-left transition-[border-color,box-shadow,transform] duration-150 hover:-translate-y-px hover:shadow-md"
        >
          {iconEl}
          <span className="min-w-0 flex-1">{body}</span>
          <ChevronRight className="size-4 text-muted transition-transform duration-150 group-hover:translate-x-0.5" aria-hidden />
        </button>
      </li>
    )

  const approveLabel = a.kind === 'signal' ? 'Ricevuto' : a.kind === 'result' ? 'Apri il lavoro' : 'Approva'
  const revoked = a.kind === 'proposal' && !!a.project && !bot?.enabled[a.project]
  return (
    <li className="item-enter">
      <div className="flex items-center gap-4 rounded-2xl border border-line bg-panel px-5 py-4 transition-shadow duration-150 hover:shadow-md">
        {iconEl}
        <button type="button" onClick={() => s.go(a.target)} className="min-w-0 flex-1 text-left">
          {body}
        </button>
        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            aria-label={`${a.kind === 'gate' ? 'Respingi' : 'Scarta'}: ${a.title}`}
            onClick={() => s.resolveAttention(a.id, 'discard')}
            className="flex items-center gap-1 rounded-full px-3 py-1.5 text-[13.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            <X className="size-3.5" aria-hidden /> {a.kind === 'gate' ? 'Respingi' : 'Scarta'}
          </button>
          <button
            type="button"
            aria-label={`${approveLabel}: ${a.title}`}
            disabled={revoked}
            title={revoked ? `${bot?.name} non ha più il permesso su ${a.project}` : undefined}
            onClick={() => s.resolveAttention(a.id, 'approve')}
            className="flex items-center gap-1 rounded-full bg-accent px-3.5 py-1.5 text-[13.5px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98] disabled:pointer-events-none disabled:opacity-35"
          >
            <Check className="size-3.5" aria-hidden /> {approveLabel}
          </button>
        </div>
      </div>
    </li>
  )
}

/* ---------- Terminale come voce della sidebar ---------- */

export function TerminalView({ project }: { project: string }) {
  return (
    <div className="flex h-full flex-col">
      <PageHeader
        left={
          <>
            {project} <span className="px-1 opacity-60">/</span> terminale
          </>
        }
      />
      <div className="min-h-0 flex-1">
        <TerminalMock project={project} />
      </div>
    </div>
  )
}
