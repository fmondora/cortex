import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import {
  Bell,
  Bot as BotIcon,
  Brain,
  Check,
  ChevronRight,
  CircleDashed,
  GitPullRequestArrow,
  Lightbulb,
  Lock,
  MessageCircleQuestion,
  Play,
  Undo2,
  Wand2,
  X,
} from 'lucide-react'
import * as D from '../data'
import { duration, ruleDiff, ruleFrom } from '../bots'
import {
  BotActions,
  BotGlyph,
  Field,
  Inline,
  LookPicker,
  MemorySection,
  PermissionPicker,
  PlatformPicker,
  SoulCardView,
  SoulEditor,
  StatusBanner,
  TriggerEditor,
} from './Bots'
import { useStore, type Attention, type AttentionKind } from '../store'
import { Conversation } from './Conversation'
import { Markdown } from './Markdown'
import { TerminalMock } from './TerminalMock'
import { AccessCheck, PageHeader, RunningDot, Segmented } from './ui'

/* ---------- Nota (un file .md) ---------- */

/** L'editor arioso delle note. `left` e `actions` arrivano dalla vista File (breadcrumb, split). */
export function NoteView({ noteId, left, actions }: { noteId: string; left?: ReactNode; actions?: ReactNode }) {
  const s = useStore()
  const note = s.notes.find((n) => n.id === noteId)
  const [mode, setMode] = useState<'read' | 'edit'>('read')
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
        <article className="mx-auto w-full max-w-[720px] px-8 pt-10 pb-24">
          {mode === 'read' ? (
            <div className="md view-enter text-[17px]">
              <Markdown text={note.body} />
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
}

export function AttentionView() {
  const s = useStore()
  return (
    <div className="flex h-full flex-col">
      <PageHeader />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[720px] px-8 pt-10 pb-24">
          <h1 className="text-[28px] font-semibold tracking-tight">Attenzioni</h1>
          <p className="mt-2 text-[16px] leading-7 text-muted">Le cose che aspettano te. Il resto può aspettare.</p>
          {s.attentions.length === 0 ? (
            <div className="view-enter mt-16 text-center">
              <p className="text-[18px] font-medium">Tutto tranquillo.</p>
              <p className="mt-1 text-muted">Niente da rivedere, nessuno in attesa.</p>
            </div>
          ) : (
            <ul className="mt-10 space-y-3">
              {s.attentions.map((a) => (
                <AttentionCard key={a.id} a={a} />
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  )
}

function AttentionCard({ a }: { a: Attention }) {
  const s = useStore()
  const Icon = ATT_ICON[a.kind]
  const actionable = a.kind === 'proposal' || a.kind === 'signal' || a.kind === 'result' || a.kind === 'memory'
  const bot = s.bots.find((b) => b.id === a.botId)
  const body = (
    <>
      <span className="block text-[15.5px] font-medium">{a.title}</span>
      <span className={`mt-0.5 text-[14px] leading-6 text-muted ${actionable ? 'line-clamp-2' : 'block truncate'}`}>
        {a.project ? `${a.project} · ` : ''}
        {a.detail}
      </span>
      {actionable && bot && a.at && (
        <span className="mt-1 block text-[12.5px] text-muted/80">
          da {bot.name} · {D.clock(a.at)}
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
            aria-label={`Scarta: ${a.title}`}
            onClick={() => s.resolveAttention(a.id, 'discard')}
            className="flex items-center gap-1 rounded-full px-3 py-1.5 text-[13.5px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            <X className="size-3.5" aria-hidden /> Scarta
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

/* ---------- Bot ---------- */

type BotTab = 'profile' | 'activity' | 'chat'

export function BotView({ botId, tab }: { botId: string; tab?: BotTab }) {
  const s = useStore()
  const bot = s.bots.find((b) => b.id === botId)
  if (!bot) return null
  // Con una colonna l'Attività sta in fondo al Profilo, come prima; con due ha una scheda sua.
  const two = s.layout === 'two'
  const active: BotTab = tab === 'activity' && !two ? 'profile' : (tab ?? 'profile')
  const convKey = `bot:${bot.id}`
  const intro = (
    <div className="mb-10 flex items-center gap-4">
      <BotGlyph icon={bot.icon} color={bot.color} size="lg" className={bot.paused || bot.archived ? 'opacity-60' : ''} />
      <div className="min-w-0">
        <h1 className="flex items-center gap-2 text-[22px] font-semibold tracking-tight">
          {bot.name}
          {(bot.paused || bot.archived) && (
            <span className="rounded-full bg-hover px-2 py-0.5 text-[12px] font-medium text-muted">{bot.archived ? 'archiviato' : 'in pausa'}</span>
          )}
        </h1>
        <p className="text-[15px] leading-6 text-muted">{bot.role}</p>
      </div>
    </div>
  )
  // «D'ora in poi …»: invece della risposta di repertorio, una proposta di modifica a SOUL.md.
  const respond = (text: string): D.Reply | null => {
    const rule = ruleFrom(text)
    if (!rule) return null
    return {
      text: "Capito. Ecco come cambierei il mio **SOUL.md**: una regola in più, il resto resta com'è. Se va bene, Applica: vale da subito.",
      card: { kind: 'soul', botId: bot.id, rule, lines: ruleDiff(bot.soul, rule).lines, status: 'open' },
    }
  }
  return (
    <div className="flex h-full flex-col">
      <PageHeader
        left="bot"
        center={
          <Segmented<BotTab>
            label="Vista del bot"
            size="sm"
            value={active}
            onChange={(t) => s.go({ kind: 'bot', botId, tab: t })}
            options={[
              { value: 'profile', label: 'Profilo' },
              ...(two ? [{ value: 'activity' as const, label: 'Attività' }] : []),
              { value: 'chat', label: 'Chat' },
            ]}
          />
        }
      />
      <div className="relative min-h-0 flex-1">
        {/* Entrambe montate: passare al Profilo non interrompe una risposta in arrivo. */}
        <div className={`absolute inset-0 ${active === 'chat' ? 'view-enter' : 'hidden'}`}>
          <Conversation
            key={bot.id}
            convKey={convKey}
            replies={D.botReplies[bot.id] ?? D.botReplies.default}
            placeholder={`Scrivi a ${bot.name}… (prova «d'ora in poi …»)`}
            footer={
              <p className="text-center text-[12.5px] text-muted">
                {bot.name} risponde con testi finti · «d'ora in poi …» propone una modifica al suo SOUL.md
              </p>
            }
            intro={intro}
            respond={respond}
            renderCard={(m) => <SoulCardView convKey={convKey} m={m} />}
          />
        </div>
        {active !== 'chat' && (
          <div key={active} className="view-enter absolute inset-0 overflow-y-auto">
            <div className="mx-auto w-full max-w-[720px] px-8 pt-8 pb-24">
              {intro}
              <StatusBanner bot={bot} />
              {active === 'activity' ? <BotActivity bot={bot} /> : <BotProfile bot={bot} withActivity={!two} />}
            </div>
          </div>
        )}
      </div>
    </div>
  )
}

function BotProfile({ bot, withActivity }: { bot: D.Bot; withActivity: boolean }) {
  const s = useStore()
  return (
    <div className="space-y-14">
      <BotActions bot={bot} />

      <Section title="SOUL.md" hint="Personalità, compiti, limiti. Si corregge qui o dalla chat con «d'ora in poi …».">
        <SoulEditor value={bot.soul} onChange={(v) => s.updateBot(bot.id, { soul: v })} label={`SOUL.md di ${bot.name}`} />
      </Section>

      <Section title="Memoria" hint="Quello che ha imparato dai giri. Non è l'anima: sono fatti piccoli, che si possono togliere.">
        <MemorySection bot={bot} />
      </Section>

      <Section title="Trigger" hint="Quando parte da solo. In pausa non parte niente.">
        <TriggerEditor value={bot.triggers} onChange={(t) => s.updateBot(bot.id, { triggers: t })} />
      </Section>

      <Section title="Permesso" hint="Quanto può fare senza chiederti, sui progetti abilitati.">
        <PermissionPicker value={bot.mode} onChange={(m) => s.updateBot(bot.id, { mode: m })} />
      </Section>

      <Section
        title="Progetti abilitati"
        hint={`${bot.name} li vede tutti, ma agisce solo su quelli spuntati. I progetti nuovi partono senza spunta. Sono le stesse caselle della barra del progetto.`}
      >
        <ul className="divide-y divide-line overflow-hidden rounded-2xl border border-line bg-panel">
          {s.projects.map((p) => (
            <li key={p.id}>
              <AccessCheck roomy botId={bot.id} project={p.id} label={p.name} />
            </li>
          ))}
        </ul>
      </Section>

      <Section title="Piattaforma">
        <PlatformPicker value={bot.platform} onChange={(p) => s.updateBot(bot.id, { platform: p })} />
      </Section>

      <Section title="Nome e aspetto">
        <div className="space-y-6">
          <div className="grid gap-4 sm:grid-cols-[1fr_2fr]">
            <Field label="Nome">
              <input
                value={bot.name}
                onChange={(e) => s.updateBot(bot.id, { name: e.target.value })}
                onBlur={(e) => !e.target.value.trim() && s.updateBot(bot.id, { name: 'Senza nome' })}
                className={fieldCls}
              />
            </Field>
            <Field label="Cosa fa, in una riga">
              <input value={bot.role} onChange={(e) => s.updateBot(bot.id, { role: e.target.value })} className={fieldCls} />
            </Field>
          </div>
          <LookPicker icon={bot.icon} color={bot.color} onChange={(p) => s.updateBot(bot.id, p)} />
        </div>
      </Section>

      {withActivity && <BotActivity bot={bot} />}
    </div>
  )
}

const fieldCls =
  'w-full rounded-xl border border-line bg-panel px-3.5 py-2.5 text-[15px] transition-colors duration-150 focus:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))] focus:outline-none'

export function BotActivity({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const on = s.projects.filter((p) => bot.enabled[p.id]).map((p) => p.name)
  const stopped = bot.paused || bot.archived
  const openAtt = new Set(s.attentions.map((a) => a.id))
  return (
    <div className="space-y-12">
      <Section
        title="Registro dei giri"
        hint={
          stopped
            ? `${bot.archived ? 'Archiviato' : 'In pausa'}: «Fai un giro adesso» non parte. ${bot.archived ? 'Ripristinalo' : 'Riprendilo'} per farlo girare.`
            : on.length
              ? `Un giro agisce solo su: ${on.join(', ')}. Gli altri li guarda e basta.`
              : 'Nessun progetto spuntato: un giro guarda e basta.'
        }
        action={
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => s.simulateMemory(bot.id)}
              title={bot.memoryMode === 'propose' ? 'Nasce una voce in attesa, e un\'Attenzione' : 'Nasce una voce già scritta, che puoi annullare'}
              className="flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
            >
              <Wand2 className="size-3.5" aria-hidden /> Simula un ricordo
            </button>
            <button
              type="button"
              onClick={() => s.runBot(bot.id)}
              disabled={stopped}
              title={stopped ? `${bot.name} è ${bot.archived ? 'archiviato' : 'in pausa'}` : undefined}
              className="flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg disabled:pointer-events-none disabled:opacity-40"
            >
              <Play className="size-3.5" aria-hidden /> Fai un giro adesso
            </button>
          </div>
        }
      >
        <MemoryNudge bot={bot} />
        <ol className="relative space-y-6 border-l border-line pl-6" aria-live="polite">
          {bot.feed.map((f) => (
            <li key={f.id} className="item-enter relative">
              <span
                className={`absolute top-2 -left-[27.5px] size-2 rounded-full ring-4 ring-[var(--bg)] ${f.run ? 'bg-accent' : 'bg-muted/50'}`}
                aria-hidden
              />
              <span className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[12.5px] text-muted tabular-nums">
                <span>{D.clock(f.at)}</span>
                {f.run && (
                  <>
                    <Chip>{f.run.trigger}</Chip>
                    {f.run.project && <span>· {f.run.project}</span>}
                    <span>·</span>
                    <Chip strong>{f.run.outcome}</Chip>
                    {f.run.ms > 0 && <span>· {duration(f.run.ms)}</span>}
                  </>
                )}
              </span>
              <span className="mt-1 block text-[15px] leading-7">
                <Inline text={f.text} />
              </span>
              {f.run && (f.run.jobId || f.run.attId) && (
                <span className="mt-1 flex flex-wrap gap-1">
                  {f.run.jobId && s.jobs.some((j) => j.id === f.run!.jobId) && (
                    <button
                      type="button"
                      onClick={() => s.go({ kind: 'job', jobId: f.run!.jobId! })}
                      className="-ml-2 flex items-center gap-1 rounded-full px-2 py-0.5 text-[13px] text-accent transition-colors duration-150 hover:bg-hover"
                    >
                      <GitPullRequestArrow className="size-3.5" aria-hidden /> Apri il Lavoro
                    </button>
                  )}
                  {f.run.attId &&
                    (openAtt.has(f.run.attId) ? (
                      <button
                        type="button"
                        onClick={() => s.go({ kind: 'attention' })}
                        className="-ml-2 flex items-center gap-1 rounded-full px-2 py-0.5 text-[13px] text-accent transition-colors duration-150 hover:bg-hover"
                      >
                        <Bell className="size-3.5" aria-hidden /> Vedi in Attenzioni
                      </button>
                    ) : (
                      <span className="px-0.5 text-[12.5px] text-muted">attenzione chiusa</span>
                    ))}
                </span>
              )}
            </li>
          ))}
        </ol>
      </Section>
    </div>
  )
}

/** Dopo «Simula un ricordo» in Attività: dice dove è finita la voce, senza obbligare ad andare nel Profilo. */
function MemoryNudge({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const last = bot.memory.at(-1)
  if (!last || (last.status !== 'pending' && !last.undo) || Date.now() - last.at > 60_000) return null
  return (
    <div key={last.id} className="item-enter mb-6 flex items-center gap-3 rounded-2xl border border-line bg-panel px-4 py-3 text-[14px]">
      <Brain className="size-4 shrink-0 text-accent" aria-hidden />
      <span className="min-w-0 flex-1">
        <span className="block text-[12.5px] text-muted">{last.status === 'pending' ? 'Ricordo in attesa del tuo sì · anche in Attenzioni' : 'Ricordo scritto da solo in MEMORY.md'}</span>
        <Inline text={last.text} />
      </span>
      {last.status === 'pending' ? (
        <>
          <button
            type="button"
            onClick={() => s.resolveMemory(bot.id, last.id, 'discard')}
            className="rounded-full px-2.5 py-1 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
          >
            Scarta
          </button>
          <button
            type="button"
            onClick={() => s.resolveMemory(bot.id, last.id, 'approve')}
            className="rounded-full bg-accent px-3 py-1 text-[13px] font-medium text-on-accent transition-opacity duration-150 hover:opacity-90"
          >
            Approva
          </button>
        </>
      ) : (
        <button
          type="button"
          onClick={() => s.resolveMemory(bot.id, last.id, 'undo')}
          className="flex items-center gap-1 rounded-full px-2.5 py-1 text-[13px] transition-colors duration-150 hover:bg-hover"
        >
          <Undo2 className="size-3.5" aria-hidden /> Annulla
        </button>
      )}
    </div>
  )
}

function Chip({ children, strong }: { children: ReactNode; strong?: boolean }) {
  return <span className={`rounded-full px-2 py-px text-[12px] ${strong ? 'bg-active text-fg' : 'bg-hover'}`}>{children}</span>
}

function Section({ title, hint, action, children }: { title: string; hint?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section>
      <div className="mb-3 flex items-center justify-between gap-3">
        <h2 className="text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">{title}</h2>
        {action}
      </div>
      {hint && <p className="-mt-1 mb-4 text-[13.5px] leading-6 text-muted">{hint}</p>}
      {children}
    </section>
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
