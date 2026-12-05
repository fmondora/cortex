import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import {
  Archive,
  Bell,
  BellOff,
  BellRing,
  Check,
  ChevronRight,
  Clock3,
  GitPullRequestArrow,
  History,
  Minus,
  Newspaper,
  Pin,
  PinOff,
  Play,
  Plus,
  RotateCcw,
  Search,
  Settings,
  Wand2,
  Workflow,
  X,
} from 'lucide-react'
import * as D from '../data'
import { ThemeOverrideGrid } from '../themes/ThemeUI'
import { DEFAULT_LIMIT, euro, logPath, RUN_COST } from '../fleet'
import { activeBotIds, loudness, useStore } from '../store'
import {
  BotActions,
  BotGlyph,
  Field,
  LookPicker,
  MemorySection,
  PermissionPicker,
  PlatformPicker,
  StatusBanner,
  TriggerEditor,
} from './Bots'
import { Markdown } from './Markdown'
import { Group, Leaf } from './Sidebar'
import { AccessCheck, PageHeader, RunningDot, Segmented, Switch } from './ui'

export const useBot = (project: string) => {
  const s = useStore()
  const id = D.botIdOf(project)
  return id ? s.bots.find((b) => b.id === id) : undefined
}

export function Section({ title, hint, action, children }: { title: string; hint?: ReactNode; action?: ReactNode; children: ReactNode }) {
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

const chipCls = 'rounded-full px-2 py-0.5 text-[12px] font-medium'
const pillBtn =
  'flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg disabled:pointer-events-none disabled:opacity-40'

/* ---------- Budget ---------- */

export function BudgetMeter({ bot, compact }: { bot: D.Bot; compact?: boolean }) {
  const { used, runs } = bot.budget
  const r = Math.min(1, used / Math.max(1, runs))
  const tone = r >= 1 ? 'var(--del-fg)' : r >= 0.8 ? 'var(--bot-amber)' : 'var(--run)'
  const label = r >= 1 ? 'budget finito' : r >= 0.8 ? 'quasi finito' : null
  return (
    <span className={`block ${compact ? 'w-24' : 'w-full'}`} title={`${used} di ${runs} giri oggi`}>
      <span className={`flex items-baseline justify-between gap-2 ${compact ? 'text-[11.5px]' : 'text-[13px]'} text-muted tabular-nums`}>
        <span>
          {used}/{runs} giri
        </span>
        {label && (
          <span className="font-medium" style={{ color: tone }}>
            {label}
          </span>
        )}
      </span>
      <span className={`mt-1 block overflow-hidden rounded-full bg-hover ${compact ? 'h-1' : 'h-1.5'}`}>
        <span className="block h-full rounded-full transition-[width] duration-300" style={{ width: `${r * 100}%`, background: tone }} />
      </span>
    </span>
  )
}

/* ---------- Quanto può disturbarti ---------- */

const NOTIFY: { id: D.Notify; label: string; help: string; icon: typeof Bell }[] = [
  { id: 'all', label: 'Tutto', help: 'Ogni proposta e segnalazione arriva in cima alle Attenzioni e conta nel badge.', icon: BellRing },
  { id: 'urgent', label: 'Solo urgenti', help: 'In cima solo le urgenti. Le altre restano in «Silenziate», in fondo, e non contano nel badge.', icon: Bell },
  { id: 'digest', label: 'Riepilogo giornaliero', help: 'Niente in cima: una riga sola, «N novità oggi», da aprire quando vuoi.', icon: Newspaper },
]
export const notifyLabel = (n: D.Notify) => NOTIFY.find((x) => x.id === n)!.label

export function NotifyPicker({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const mine = s.attentions.filter((a) => a.botId === bot.id)
  const loud = mine.filter((a) => loudness(a, s.bots) === 'loud').length
  return (
    <div className="space-y-3">
      <div role="radiogroup" aria-label="Quanto può disturbarti" className="divide-y divide-line overflow-hidden rounded-2xl border border-line bg-panel">
        {NOTIFY.map((n) => {
          const on = bot.notify === n.id
          return (
            <button
              key={n.id}
              type="button"
              role="radio"
              aria-checked={on}
              onClick={() => s.updateBot(bot.id, { notify: n.id })}
              className="flex w-full items-start gap-3.5 px-5 py-3.5 text-left transition-colors duration-150 hover:bg-hover"
            >
              <span
                aria-hidden
                className={`mt-1 grid size-[18px] shrink-0 place-items-center rounded-full border-[1.5px] transition-colors duration-150 ${
                  on ? 'border-accent' : 'border-[color-mix(in_oklab,var(--muted)_55%,transparent)]'
                }`}
              >
                {on && <span className="check-pop size-2 rounded-full bg-accent" />}
              </span>
              <span className="min-w-0 flex-1">
                <span className="flex items-center gap-1.5 text-[15px] font-medium">
                  <n.icon className="size-3.5 text-muted" aria-hidden /> {n.label}
                </span>
                <span className="block text-[13px] leading-5 text-muted">{n.help}</span>
              </span>
            </button>
          )
        })}
      </div>
      <p key={bot.notify + mine.length} className="fade-in text-[13px] text-muted">
        {mine.length === 0
          ? 'Adesso non ha Attenzioni aperte.'
          : `Adesso: ${mine.length} Attenzioni aperte, ${loud} in cima${
              mine.length - loud ? `, ${mine.length - loud} ${bot.notify === 'digest' ? 'nel riepilogo' : 'silenziate'}` : ''
            }.`}{' '}
        {mine.length > 0 && (
          <button type="button" onClick={() => s.go({ kind: 'attention' })} className="font-medium text-accent hover:underline">
            Vedi in Attenzioni
          </button>
        )}
      </p>
    </div>
  )
}

/* ---------- Inattivo da tre settimane ---------- */

export const idleSuggested = (b: D.Bot) => !b.archived && !b.idleDismissed && (b.idleDays ?? 0) >= 21

export function IdleSuggestion({ bot, compact }: { bot: D.Bot; compact?: boolean }) {
  const s = useStore()
  if (!idleSuggested(bot)) return null
  return (
    <div className={`item-enter flex items-center gap-3 rounded-2xl border border-dashed border-line ${compact ? 'px-4 py-2.5' : 'mb-8 px-5 py-3'} text-[14px]`}>
      <Clock3 className="size-4 shrink-0 text-muted" aria-hidden />
      <span className="min-w-0 flex-1">
        {compact && <span className="font-medium">{bot.name}: </span>}
        <span className="text-muted">inattivo da {bot.idleDays} giorni (più di 3 settimane): archiviare?</span>
      </span>
      <button type="button" onClick={() => s.dismissIdle(bot.id)} className="rounded-full px-3 py-1 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg">
        Ignora
      </button>
      <button
        type="button"
        onClick={() => s.setArchived(bot.id, true)}
        className="flex items-center gap-1.5 rounded-full bg-accent px-3 py-1 text-[13px] font-medium text-on-accent transition-opacity duration-150 hover:opacity-90"
      >
        <Archive className="size-3.5" aria-hidden /> Archivia
      </button>
    </div>
  )
}

/* ---------- SOUL.md, con la cronologia ---------- */

function lineDelta(a: string, b: string) {
  const A = a.split('\n')
  const B = b.split('\n')
  const setA = new Set(A)
  const setB = new Set(B)
  return { add: B.filter((l) => l.trim() && !setA.has(l)).length, del: A.filter((l) => l.trim() && !setB.has(l)).length }
}

export function SoulFileView({ bot, left, actions }: { bot: D.Bot; left: ReactNode; actions?: ReactNode }) {
  const s = useStore()
  const [mode, setMode] = useState<'read' | 'edit'>('read')
  const [histOpen, setHistOpen] = useState(false)
  const [peek, setPeek] = useState<string | null>(null)
  const taRef = useRef<HTMLTextAreaElement>(null)
  const { snapshotSoul } = s

  useLayoutEffect(() => {
    const t = taRef.current
    if (!t) return
    t.style.height = '0px'
    t.style.height = `${t.scrollHeight}px`
  }, [bot.soul, mode])

  // Uscire da «Modifica» (o dalla vista) salva una versione, se il testo è cambiato.
  const editing = useRef(false)
  editing.current = mode === 'edit'
  useEffect(() => () => void (editing.current && snapshotSoul(bot.id, 'Modifica a mano')), [bot.id, snapshotSoul])
  const switchMode = (m: 'read' | 'edit') => {
    if (mode === 'edit' && m === 'read') snapshotSoul(bot.id, 'Modifica a mano')
    setMode(m)
  }

  const versions = [...bot.history].reverse()
  const shown = peek ? (bot.history.find((v) => v.id === peek)?.soul ?? bot.soul) : bot.soul
  const dirty = bot.history.at(-1)?.soul !== bot.soul

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        left={left}
        right={
          <div className="flex items-center gap-1.5">
            {actions}
            <button
              type="button"
              aria-expanded={histOpen}
              onClick={() => setHistOpen((o) => !o)}
              className={`flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[13px] transition-colors duration-150 ${
                histOpen ? 'bg-active text-fg' : 'text-muted hover:bg-hover hover:text-fg'
              }`}
            >
              <History className="size-3.5" aria-hidden /> Cronologia <span className="tabular-nums">· {bot.history.length}</span>
            </button>
            <Segmented<'read' | 'edit'>
              label="Modalità di SOUL.md"
              size="sm"
              value={mode}
              onChange={switchMode}
              options={[
                { value: 'read', label: 'Lettura' },
                { value: 'edit', label: 'Modifica' },
              ]}
            />
          </div>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <article className="mx-auto w-full max-w-[var(--read)] px-8 pt-8 pb-24">
          {histOpen && (
            <section aria-label="Cronologia di SOUL.md" className="item-enter mb-10 overflow-hidden rounded-2xl border border-line bg-panel">
              <header className="flex items-center justify-between border-b border-line px-5 py-2.5 text-[13px]">
                <span className="flex items-center gap-2">
                  <History className="size-3.5 text-accent" aria-hidden /> <span className="font-medium">Cronologia</span>
                  <span className="text-muted">come un piccolo git: ogni versione ha una data e una riga</span>
                </span>
                <button type="button" aria-label="Chiudi la cronologia" onClick={() => setHistOpen(false)} className="grid size-7 place-items-center rounded-full text-muted hover:bg-hover hover:text-fg">
                  <X className="size-3.5" aria-hidden />
                </button>
              </header>
              <ol className="divide-y divide-line">
                {dirty && (
                  <li className="flex items-center gap-3 px-5 py-2.5 text-[13.5px] text-muted">
                    <span className="size-2 rounded-full border border-accent" aria-hidden />
                    <span className="flex-1">Modifiche non ancora salvate: diventano una versione quando torni a «Lettura».</span>
                  </li>
                )}
                {versions.map((v, i) => {
                  const current = i === 0
                  const delta = lineDelta(v.soul, bot.soul)
                  const same = v.soul === bot.soul
                  return (
                    <li key={v.id} className={`flex items-center gap-3 px-5 py-3 transition-colors duration-150 ${peek === v.id ? 'bg-[color-mix(in_oklab,var(--accent)_6%,transparent)]' : ''}`}>
                      <span className={`size-2 shrink-0 rounded-full ${current ? 'bg-accent' : 'bg-muted/50'}`} aria-hidden />
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[14.5px]">{v.msg}</span>
                        <span className="block text-[12px] text-muted tabular-nums">
                          {D.clock(v.at)} · {new Date(v.at).toLocaleDateString('it-IT', { day: 'numeric', month: 'short' })}
                          {!same && (
                            <>
                              {' '}
                              · ripristinandola <span className="text-[var(--add-fg)]">+{delta.del}</span> <span className="text-[var(--del-fg)]">−{delta.add}</span> righe
                            </>
                          )}
                        </span>
                      </span>
                      {current && !dirty ? (
                        <span className={`${chipCls} bg-hover text-muted`}>attuale</span>
                      ) : (
                        <>
                          <button
                            type="button"
                            aria-pressed={peek === v.id}
                            onClick={() => setPeek((p) => (p === v.id ? null : v.id))}
                            className="rounded-full px-2.5 py-1 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
                          >
                            {peek === v.id ? 'Nascondi' : 'Guarda'}
                          </button>
                          <button
                            type="button"
                            disabled={same}
                            onClick={() => {
                              s.restoreSoul(bot.id, v.id)
                              setPeek(null)
                              setMode('read')
                            }}
                            className="flex items-center gap-1 rounded-full px-2.5 py-1 text-[13px] font-medium text-accent transition-colors duration-150 hover:bg-hover disabled:opacity-35"
                          >
                            <RotateCcw className="size-3.5" aria-hidden /> Ripristina
                          </button>
                        </>
                      )}
                    </li>
                  )
                })}
              </ol>
            </section>
          )}
          {peek && (
            <p className="fade-in mb-6 flex items-center gap-2 rounded-xl bg-hover px-4 py-2 text-[13.5px] text-muted">
              Stai guardando una versione vecchia. «Ripristina» la rimette come versione nuova; niente si perde.
              <button type="button" onClick={() => setPeek(null)} className="ml-auto font-medium text-accent">
                Torna all'attuale
              </button>
            </p>
          )}
          {mode === 'read' || peek ? (
            <div key={peek ?? 'now'} className="md md-note view-enter">
              <Markdown text={shown} />
            </div>
          ) : (
            <textarea
              ref={taRef}
              value={bot.soul}
              aria-label={`SOUL.md di ${bot.name}`}
              onChange={(e) => s.updateBot(bot.id, { soul: e.target.value })}
              spellCheck
              className="view-enter block w-full resize-none overflow-hidden bg-transparent font-mono text-[15px] leading-[1.8] focus:outline-none"
            />
          )}
        </article>
      </div>
    </div>
  )
}

/* ---------- MEMORY.md ---------- */

export function MemoryFileView({ bot, left, actions }: { bot: D.Bot; left: ReactNode; actions?: ReactNode }) {
  return (
    <div className="flex h-full flex-col">
      <PageHeader left={left} right={actions} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <article className="mx-auto w-full max-w-[var(--read)] px-8 pt-8 pb-24">
          <h1 className="text-[28px] font-semibold tracking-tight">Memoria di {bot.name}</h1>
          <p className="mt-2 mb-8 text-[15px] leading-7 text-muted">
            Quello che ha imparato dai giri. Non è l'anima: sono fatti piccoli, che si possono togliere.
          </p>
          <MemorySection bot={bot} />
        </article>
      </div>
    </div>
  )
}

/* ---------- Registro: un file per giorno, in sola lettura ---------- */

export function LogFileView({ bot, body, path, left }: { bot: D.Bot; body: string; path: string; left: ReactNode }) {
  const s = useStore()
  const open = new Set(s.attentions.map((a) => a.id))
  const links = bot.feed.filter((f) => logPath(f.at) === path && f.run && (f.run.jobId || f.run.attId))
  return (
    <div className="flex h-full flex-col">
      <PageHeader left={left} right={<RunButton bot={bot} />} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <article className="mx-auto w-full max-w-[var(--read)] px-8 pt-6 pb-24">
          <p className="mb-6 flex items-center gap-2 text-[13px] text-muted">
            <span className="rounded-full bg-hover px-2.5 py-0.5 text-[12px]">sola lettura</span>
            lo scrive {bot.name} a ogni giro
          </p>
          <div className="md view-enter">
            <Markdown text={body} />
          </div>
          {links.length > 0 && (
            <div className="mt-10 border-t border-line pt-6">
              <h2 className="mb-3 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Collegamenti di oggi</h2>
              <ul className="space-y-1">
                {links.map((f) => (
                  <li key={f.id} className="flex flex-wrap items-center gap-2 text-[14px]">
                    <span className="w-12 text-muted tabular-nums">{new Date(f.at).toLocaleTimeString('it-IT', { hour: '2-digit', minute: '2-digit' })}</span>
                    {f.run?.jobId && s.jobs.some((j) => j.id === f.run!.jobId) && (
                      <button type="button" onClick={() => s.go({ kind: 'job', jobId: f.run!.jobId! })} className="flex items-center gap-1 rounded-full px-2 py-0.5 text-accent hover:bg-hover">
                        <GitPullRequestArrow className="size-3.5" aria-hidden /> Apri il Lavoro
                      </button>
                    )}
                    {f.run?.attId &&
                      (open.has(f.run.attId) ? (
                        <button type="button" onClick={() => s.go({ kind: 'attention' })} className="flex items-center gap-1 rounded-full px-2 py-0.5 text-accent hover:bg-hover">
                          <Bell className="size-3.5" aria-hidden /> Vedi in Attenzioni
                        </button>
                      ) : (
                        <span className="text-[13px] text-muted">attenzione chiusa</span>
                      ))}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </article>
      </div>
    </div>
  )
}

function RunButton({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const stopped = bot.paused || bot.archived
  const broke = bot.budget.used >= bot.budget.runs
  return (
    <button
      type="button"
      onClick={() => s.runBot(bot.id)}
      disabled={stopped || broke}
      title={stopped ? `${bot.name} è ${bot.archived ? 'archiviato' : 'in pausa'}` : broke ? 'Budget di oggi finito' : undefined}
      className={pillBtn}
    >
      <Play className="size-3.5" aria-hidden /> Fai un giro adesso
    </button>
  )
}

/* ---------- bot.json: modulo o file ---------- */

export function ConfigView({ bot, left, raw }: { bot: D.Bot; left: ReactNode; raw: ReactNode }) {
  const [mode, setMode] = useState<'form' | 'file'>('form')
  return (
    <div className="flex h-full flex-col">
      <PageHeader
        left={left}
        right={
          <Segmented<'form' | 'file'>
            label="Come vedere bot.json"
            size="sm"
            value={mode}
            onChange={setMode}
            options={[
              { value: 'form', label: 'Modulo' },
              { value: 'file', label: 'File' },
            ]}
          />
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto">
        {mode === 'form' ? (
          <div key="form" className="view-enter mx-auto w-full max-w-[720px] px-8 pt-8 pb-24">
            <BotSettingsForm bot={bot} />
          </div>
        ) : (
          <div key="file" className="view-enter">
            <p className="mx-auto w-full max-w-[920px] px-8 pt-6 text-[13.5px] leading-6 text-muted">
              Lo stesso stato del Modulo, scritto come file. Si riscrive da solo quando cambi qualcosa nel Modulo.
            </p>
            {raw}
          </div>
        )}
      </div>
    </div>
  )
}

const fieldCls =
  'w-full rounded-xl border border-line bg-panel px-3.5 py-2.5 text-[15px] transition-colors duration-150 focus:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))] focus:outline-none'

export function BotSettingsForm({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const cost = (n: number) => euro(n * RUN_COST)
  return (
    <div>
      <div className="mb-8 flex items-center gap-4">
        <BotGlyph icon={bot.icon} color={bot.color} size="lg" round className={bot.paused || bot.archived ? 'opacity-60' : ''} />
        <div className="min-w-0">
          <h1 className="flex items-center gap-2 text-[22px] font-semibold tracking-tight">
            Impostazioni di {bot.name}
            {(bot.paused || bot.archived) && <span className={`${chipCls} bg-hover text-muted`}>{bot.archived ? 'archiviato' : 'in pausa'}</span>}
          </h1>
          <p className="font-mono text-[13px] text-muted">
            {D.BOTS_ROOT}/{bot.slug}/bot.json
          </p>
        </div>
      </div>
      <StatusBanner bot={bot} />
      <IdleSuggestion bot={bot} />
      <div className="space-y-14">
        <BotActions bot={bot} />

        <Section title="Tema della cartella" hint="Come si vedono la sua chat, i suoi file e le sue Impostazioni. «Come l'app» segue il tema scelto in Impostazioni.">
          <ThemeOverrideGrid target={D.botKey(bot.id)} />
        </Section>

        <Section title="Quanto può disturbarti" hint="Decide dove finiscono le sue Attenzioni. Non cambia cosa fa: cambia quanto ti interrompe.">
          <NotifyPicker bot={bot} />
        </Section>

        <Section title="Budget giornaliero" hint="Quanti giri può fare in un giorno. Finito il budget, «Fai un giro adesso» si spegne fino a domani.">
          <div className="space-y-4 rounded-2xl border border-line bg-panel px-5 py-4">
            <BudgetMeter bot={bot} />
            <div className="flex flex-wrap items-center gap-3 text-[14px]">
              <span className="text-muted">Giri al giorno</span>
              <span className="inline-flex items-center rounded-full bg-hover p-0.5">
                <button
                  type="button"
                  aria-label="Un giro in meno"
                  onClick={() => s.updateBot(bot.id, { budget: { ...bot.budget, runs: Math.max(1, bot.budget.runs - 1) } })}
                  className="grid size-7 place-items-center rounded-full hover:bg-panel"
                >
                  <Minus className="size-3.5" aria-hidden />
                </button>
                <span className="w-8 text-center font-medium tabular-nums">{bot.budget.runs}</span>
                <button
                  type="button"
                  aria-label="Un giro in più"
                  onClick={() => s.updateBot(bot.id, { budget: { ...bot.budget, runs: bot.budget.runs + 1 } })}
                  className="grid size-7 place-items-center rounded-full hover:bg-panel"
                >
                  <Plus className="size-3.5" aria-hidden />
                </button>
              </span>
              <span className="ml-auto text-[13px] text-muted tabular-nums">
                costo finto: {cost(bot.budget.used)} di {cost(bot.budget.runs)} oggi
              </span>
            </div>
          </div>
        </Section>

        <Section title="Permesso" hint="Quanto può fare senza chiederti, sui progetti abilitati.">
          <PermissionPicker value={bot.mode} onChange={(m) => s.updateBot(bot.id, { mode: m })} />
        </Section>

        <Section
          title="Memoria"
          action={
            <button type="button" onClick={() => s.go({ kind: 'file', project: D.botKey(bot.id), path: 'MEMORY.md' })} className={pillBtn}>
              Apri MEMORY.md
            </button>
          }
        >
          <Segmented<D.MemoryMode>
            label={`Memoria di ${bot.name}`}
            value={bot.memoryMode}
            onChange={(m) => s.updateBot(bot.id, { memoryMode: m })}
            options={[
              { value: 'propose', label: 'Propone e approvo io' },
              { value: 'auto', label: 'Scrive da sola' },
            ]}
          />
        </Section>

        <Section title="Trigger" hint="Quando parte da solo. In pausa non parte niente.">
          <TriggerEditor value={bot.triggers} onChange={(t) => s.updateBot(bot.id, { triggers: t })} />
        </Section>

        <Section title="Progetti abilitati" hint="Li vede tutti, agisce solo su quelli spuntati. Sono le stesse caselle della barra del progetto.">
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

        <Section title="Nome, aspetto e gruppo">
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
            <Field label="Gruppo" hint="Serve a ritrovarlo in «Tutti i bot».">
              <select value={bot.group} onChange={(e) => s.updateBot(bot.id, { group: e.target.value as D.BotGroup })} className={fieldCls}>
                {D.GROUPS.map((g) => (
                  <option key={g}>{g}</option>
                ))}
              </select>
            </Field>
            <LookPicker icon={bot.icon} color={bot.color} onChange={(p) => s.updateBot(bot.id, p)} />
            <div className="flex items-center gap-4 rounded-2xl border border-line bg-panel px-5 py-3.5">
              <span className="min-w-0 flex-1">
                <span className="block text-[15px] font-medium">Fissato nella barra</span>
                <span className="block text-[13px] leading-5 text-muted">Resta nella barra 1 anche quando non lavora e non ti cerca.</span>
              </span>
              <Switch checked={!!bot.pinned} onChange={() => s.togglePin(bot.id)} label={`Fissa ${bot.name} nella barra`} />
            </div>
          </div>
        </Section>
      </div>
    </div>
  )
}

/* ---------- Barra 2 del bot: scheda Agenti ---------- */

export function BotAgentsTab({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const key = D.botKey(bot.id)
  const running = s.jobs.filter((j) => j.botId === bot.id && j.status === 'running')
  const other = s.jobs.filter((j) => j.botId === bot.id && j.status !== 'running')
  const queued = Object.entries(s.queue).flatMap(([p, es]) => es.map((e, i) => ({ ...e, project: p, pos: i + 1 })).filter((e) => e.botId === bot.id))
  const runs = bot.feed.filter((f) => f.run).slice(0, 6)
  const isLog = (p: string) => s.view.kind === 'file' && s.view.project === key && s.view.path === p
  const live = s.runs.filter((r) => r.status === 'running' && r.by.type === 'bot' && r.by.botId === bot.id)
  const onMap = s.view.kind === 'agents' && s.view.project === key
  return (
    <>
      <button
        type="button"
        aria-current={onMap ? 'page' : undefined}
        onClick={() => s.go({ kind: 'agents', project: key })}
        className={`mx-1 mb-2 flex w-[calc(100%-0.5rem)] items-center gap-2.5 rounded-xl border border-line px-3 py-2.5 text-left transition-colors duration-150 ${onMap ? 'bg-active' : 'bg-panel hover:bg-hover'}`}
      >
        <Workflow className="size-4 text-accent" aria-hidden />
        <span className="min-w-0 flex-1">
          <span className="block text-[14px] font-medium">Cosa c'è nella cartella</span>
          <span className="block truncate text-[12px] text-muted">istruzioni, memoria, e cosa usa sui progetti</span>
        </span>
        <ChevronRight className="size-3.5 text-muted" aria-hidden />
      </button>
      <div className="flex flex-wrap gap-1 px-1 pb-1">
        <RunButton bot={bot} />
        <button type="button" onClick={() => s.simulateMemory(bot.id)} className={pillBtn} title="Una voce nuova in MEMORY.md">
          <Wand2 className="size-3.5" aria-hidden /> Simula un ricordo
        </button>
      </div>
      <div className="px-3 pt-1 pb-2">
        <BudgetMeter bot={bot} />
      </div>
      <Group label="In esecuzione">
        {live.map((r) => (
          <li key={r.id}>
            <button
              type="button"
              onClick={() =>
                s.go(
                  r.target.type === 'pipeline'
                    ? { kind: 'agents', project: r.project, page: { type: 'pipeline', id: r.target.pipelineId, run: r.id } }
                    : r.target.type === 'agent'
                      ? { kind: 'agents', project: r.project, page: { type: 'agent', id: r.target.agentId } }
                      : { kind: 'agents', project: r.project },
                )
              }
              className="flex w-full items-start gap-2.5 rounded-lg px-3 py-2 text-left transition-colors duration-150 hover:bg-hover"
            >
              <span className="mt-1.5">
                <RunningDot label="in esecuzione" />
              </span>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[14px]">{r.title}</span>
                <span className="block text-[12px] text-muted">su {r.project} · {r.target.type === 'agent' ? `agente ${r.target.agentId}` : r.target.type === 'pipeline' ? 'pipeline' : 'sessione'}</span>
              </span>
            </button>
          </li>
        ))}
        {running.length === 0 && queued.length === 0 && live.length === 0 && <li className="px-3 py-1.5 text-[13px] text-muted">Nessun giro in corso.</li>}
        {running.map((j) => (
          <li key={j.id}>
            <button
              type="button"
              onClick={() => s.go({ kind: 'job', jobId: j.id })}
              className="flex w-full items-start gap-2.5 rounded-lg px-3 py-2 text-left transition-colors duration-150 hover:bg-hover"
            >
              <span className="mt-1.5">
                <RunningDot label="in esecuzione" />
              </span>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[14px]">{j.title}</span>
                <span className="block text-[12px] text-muted">su {j.project} · {j.steps?.find((st) => !st.done)?.label ?? 'in corso'}</span>
              </span>
            </button>
          </li>
        ))}
        {queued.map((e) => (
          <li key={e.id} className="flex items-start gap-2.5 px-3 py-2">
            <Clock3 className="mt-0.5 size-3.5 text-muted" aria-hidden />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-[14px]">{e.draft.title}</span>
              <span className="block text-[12px] text-muted">in coda su {e.project} · {e.pos}º</span>
            </span>
          </li>
        ))}
      </Group>
      <Group label="Giri recenti">
        {runs.length === 0 && <li className="px-3 py-1.5 text-[13px] text-muted">Ancora nessun giro.</li>}
        {runs.map((f) => (
          <Leaf
            key={f.id}
            label={`${D.clock(f.at)} · ${f.run!.outcome}`}
            active={isLog(logPath(f.at))}
            onClick={() => s.go({ kind: 'file', project: key, path: logPath(f.at) })}
            trailing={<span className="shrink-0 truncate text-[11.5px] text-muted">{f.run!.project ?? f.run!.trigger}</span>}
          />
        ))}
      </Group>
      <Group label="Lavori aperti sui progetti">
        {other.length === 0 && <li className="px-3 py-1.5 text-[13px] text-muted">Nessun Lavoro aperto.</li>}
        {other.map((j) => (
          <Leaf
            key={j.id}
            label={j.title}
            active={false}
            onClick={() => s.go({ kind: 'job', jobId: j.id })}
            trailing={<span className="shrink-0 text-[11.5px] text-muted">{j.project}</span>}
          />
        ))}
      </Group>
    </>
  )
}

/** In fondo alla barra 2 del bot: la voce che apre il modulo. */
export function SettingsLink({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const here = s.view.kind === 'file' && s.view.project === D.botKey(bot.id) && s.view.path === 'bot.json'
  return (
    <button
      type="button"
      aria-current={here ? 'page' : undefined}
      onClick={() => s.go({ kind: 'file', project: D.botKey(bot.id), path: 'bot.json' })}
      className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-[14px] transition-colors duration-150 ${here ? 'bg-active font-medium' : 'hover:bg-hover'}`}
    >
      <Settings className="size-3.5 text-muted" aria-hidden />
      <span className="flex-1">Impostazioni bot</span>
      <span className="text-[12px] font-normal text-muted">{notifyLabel(bot.notify).toLowerCase()}</span>
    </button>
  )
}

/** Dopo «Crea bot»: la cartella esiste, e si vede cosa contiene. */
export function FreshFolder({ bot }: { bot: D.Bot }) {
  const s = useStore()
  if (s.fresh !== bot.id) return null
  const key = D.botKey(bot.id)
  return (
    <div className="item-enter mt-6 rounded-2xl border border-line bg-panel px-5 py-4">
      <p className="flex items-center gap-2 text-[15px] font-medium">
        <Check className="size-4 text-[var(--run)]" aria-hidden /> Cartella creata
      </p>
      <p className="mt-1 text-[14px] leading-6 text-muted">
        <span className="font-mono text-[13px] text-fg">
          {D.BOTS_ROOT}/{bot.slug}/
        </span>{' '}
        con SOUL.md, MEMORY.md (vuota), bot.json, le istruzioni del gruppo {bot.group} e il registro. Si apre come un progetto: File, Agenti, Chat.
      </p>
      <div className="mt-3 flex flex-wrap gap-1">
        <button type="button" onClick={() => s.go({ kind: 'file', project: key, path: 'SOUL.md' })} className={pillBtn}>
          Apri SOUL.md
        </button>
        <button type="button" onClick={() => s.go({ kind: 'file', project: key, path: 'bot.json' })} className={pillBtn}>
          Impostazioni bot
        </button>
        <button type="button" onClick={() => s.newChat(key)} className={pillBtn}>
          Scrivigli
        </button>
      </div>
    </div>
  )
}

/* ---------- Tutti i bot ---------- */

type StateFilter = 'all' | 'active' | 'paused' | 'archived'

export function AllBotsView() {
  const s = useStore()
  const [q, setQ] = useState('')
  const [group, setGroup] = useState<D.BotGroup | 'all'>('all')
  const [project, setProject] = useState('all')
  const [state, setState] = useState<StateFilter>('all')
  const busy = useMemo(() => activeBotIds(s.jobs), [s.jobs])
  const attBy = useMemo(() => {
    const m = new Map<string, number>()
    for (const a of s.attentions) if (a.botId) m.set(a.botId, (m.get(a.botId) ?? 0) + 1)
    return m
  }, [s.attentions])
  const inRail = s.bots.filter((b) => !b.archived && (b.pinned || busy.has(b.id))).length
  const needle = q.trim().toLowerCase()
  const list = s.bots.filter(
    (b) =>
      (!needle || b.name.toLowerCase().includes(needle) || b.role.toLowerCase().includes(needle)) &&
      (group === 'all' || b.group === group) &&
      (project === 'all' || b.enabled[project]) &&
      (state === 'all' ||
        (state === 'archived' ? b.archived : state === 'paused' ? b.paused && !b.archived : !b.paused && !b.archived)),
  )
  const idle = s.bots.filter(idleSuggested)
  const selectCls = 'rounded-full border border-line bg-panel px-3 py-1.5 text-[13.5px] focus:outline-none focus-visible:border-[var(--ring)]'

  return (
    <div className="flex h-full flex-col">
      <PageHeader left="bot" />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[860px] px-8 pt-8 pb-24">
          <div className="flex items-end justify-between gap-4">
            <div>
              <h1 className="text-[28px] font-semibold tracking-tight">Tutti i bot</h1>
              <p className="mt-1 text-[15px] text-muted tabular-nums">
                {s.bots.length} bot, ognuno nella sua cartella in <span className="font-mono text-[13.5px]">{D.BOTS_ROOT}/</span>. Nella barra ne vedi {inRail}: i fissati e quelli
                al lavoro, più chi ti cerca.
              </p>
            </div>
            <button
              type="button"
              onClick={() => s.openNewBot(true)}
              className="flex shrink-0 items-center gap-1.5 rounded-full bg-accent px-4 py-2 text-[14px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98]"
            >
              <Plus className="size-4" aria-hidden /> Nuovo bot
            </button>
          </div>

          {idle.length > 0 && (
            <section aria-label="Suggerimenti di archivio" className="mt-8 space-y-2">
              <h2 className="text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Fermi da tre settimane · {idle.length}</h2>
              {idle.map((b) => (
                <IdleSuggestion key={b.id} bot={b} compact />
              ))}
            </section>
          )}

          <div className="sticky top-0 z-10 -mx-8 mt-8 space-y-3 bg-bg px-8 py-3">
            <label className="flex items-center gap-2.5 rounded-full border border-line bg-panel px-4 py-2.5 transition-[border-color] duration-150 focus-within:border-[color-mix(in_oklab,var(--accent)_45%,var(--line))]">
              <Search className="size-4 shrink-0 text-muted" aria-hidden />
              <input
                autoFocus
                value={q}
                onChange={(e) => setQ(e.target.value)}
                onKeyDown={(e) => e.key === 'Escape' && setQ('')}
                aria-label="Cerca un bot per nome o per cosa fa"
                placeholder="Cerca per nome o per cosa fa…"
                className="min-w-0 flex-1 bg-transparent text-[15px] placeholder:text-muted/70 focus:outline-none"
              />
              <span className="text-[12.5px] text-muted tabular-nums">{list.length}</span>
            </label>
            <div className="flex flex-wrap items-center gap-2">
              <Segmented<StateFilter>
                label="Stato"
                size="sm"
                value={state}
                onChange={setState}
                options={[
                  { value: 'all', label: 'Tutti' },
                  { value: 'active', label: 'Attivi' },
                  { value: 'paused', label: 'In pausa' },
                  { value: 'archived', label: 'Archiviati' },
                ]}
              />
              <select aria-label="Gruppo" value={group} onChange={(e) => setGroup(e.target.value as D.BotGroup | 'all')} className={selectCls}>
                <option value="all">Tutti i gruppi</option>
                {D.GROUPS.map((g) => (
                  <option key={g} value={g}>
                    {g} · {s.bots.filter((b) => b.group === g).length}
                  </option>
                ))}
              </select>
              <select aria-label="Progetto" value={project} onChange={(e) => setProject(e.target.value)} className={selectCls}>
                <option value="all">Qualsiasi progetto</option>
                {s.projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    può agire su {p.name} · {s.bots.filter((b) => b.enabled[p.id]).length}
                  </option>
                ))}
              </select>
            </div>
          </div>

          {list.length === 0 && <p className="view-enter mt-16 text-center text-muted">Nessun bot con questi filtri.</p>}
          {D.GROUPS.map((g) => {
            const rows = list.filter((b) => b.group === g)
            if (!rows.length) return null
            return (
              <section key={g} className="mt-8">
                <h2 className="mb-2 px-1 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">
                  {g} · {rows.length}
                </h2>
                <ul className="divide-y divide-line overflow-hidden rounded-2xl border border-line bg-panel">
                  {rows.map((b) => (
                    <BotRow key={b.id} bot={b} busy={busy.has(b.id)} att={attBy.get(b.id) ?? 0} />
                  ))}
                </ul>
              </section>
            )
          })}
        </div>
      </div>
    </div>
  )
}

function BotRow({ bot, busy, att }: { bot: D.Bot; busy: boolean; att: number }) {
  const s = useStore()
  const on = s.projects.filter((p) => bot.enabled[p.id]).map((p) => p.name)
  return (
    <li className={`group flex items-center gap-3 px-4 py-3 transition-colors duration-150 hover:bg-hover ${bot.archived ? 'opacity-70' : ''}`}>
      <button type="button" onClick={() => s.openBot(bot.id)} className="flex min-w-0 flex-1 items-center gap-3 text-left">
        <BotGlyph icon={bot.icon} color={bot.color} size="sm" round className={bot.paused || bot.archived ? 'opacity-50' : ''} />
        <span className="min-w-0 flex-1">
          <span className="flex flex-wrap items-center gap-1.5 text-[15px] font-medium">
            {bot.name}
            {busy && (
              <span className={`${chipCls} flex items-center gap-1.5 bg-[color-mix(in_oklab,var(--run)_14%,transparent)]`}>
                <RunningDot label="" /> al lavoro
              </span>
            )}
            {bot.paused && !bot.archived && <span className={`${chipCls} bg-hover text-muted`}>in pausa</span>}
            {bot.archived && <span className={`${chipCls} bg-hover text-muted`}>archiviato</span>}
            {att > 0 && <span className={`${chipCls} bg-[color-mix(in_oklab,var(--accent)_14%,transparent)]`}>{att} attenzioni</span>}
            {bot.notify !== 'all' && (
              <span className={`${chipCls} flex items-center gap-1 font-normal text-muted`}>
                <BellOff className="size-3" aria-hidden /> {notifyLabel(bot.notify).toLowerCase()}
              </span>
            )}
          </span>
          <span className="block truncate text-[13px] text-muted">
            {bot.role} · {on.length ? `agisce su ${on.join(', ')}` : 'guarda soltanto'}
          </span>
        </span>
        <BudgetMeter bot={bot} compact />
        <ChevronRight className="size-4 shrink-0 text-muted opacity-0 transition-opacity duration-150 group-hover:opacity-100" aria-hidden />
      </button>
      <button
        type="button"
        aria-pressed={!!bot.pinned}
        aria-label={bot.pinned ? `Togli ${bot.name} dalla barra` : `Fissa ${bot.name} nella barra`}
        title={bot.pinned ? 'Fissato nella barra: clic per toglierlo' : 'Fissa nella barra'}
        onClick={() => s.togglePin(bot.id)}
        disabled={bot.archived}
        className={`grid size-8 shrink-0 place-items-center rounded-full transition-colors duration-150 disabled:opacity-30 ${
          bot.pinned ? 'bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] text-accent' : 'text-muted hover:bg-active hover:text-fg'
        }`}
      >
        {bot.pinned ? <Pin className="size-3.5 fill-current" aria-hidden /> : <PinOff className="size-3.5" aria-hidden />}
      </button>
    </li>
  )
}

/** Il pezzo «coda» della scheda Agenti di un progetto: massimo contemporanei, chi lavora, chi aspetta. */
export function ProjectQueue({ project }: { project: string }) {
  const s = useStore()
  const max = s.limits[project] ?? DEFAULT_LIMIT
  const running = s.jobs.filter((j) => j.project === project && j.status === 'running').length
  const queue = s.queue[project] ?? []
  return (
    <div className="mx-1 mb-1 rounded-xl border border-line bg-panel px-3 py-2.5">
      <div className="flex items-center gap-2 text-[13px]">
        <span className="min-w-0 flex-1 text-muted">
          Bot contemporanei: <span className="font-medium text-fg tabular-nums">{running}</span> di
        </span>
        <span className="inline-flex items-center rounded-full bg-hover p-0.5">
          <button type="button" aria-label="Massimo più basso" onClick={() => s.setLimit(project, max - 1)} className="grid size-6 place-items-center rounded-full hover:bg-panel">
            <Minus className="size-3" aria-hidden />
          </button>
          <span className="w-5 text-center font-medium tabular-nums" aria-label={`massimo ${max}`}>
            {max}
          </span>
          <button type="button" aria-label="Massimo più alto" onClick={() => s.setLimit(project, max + 1)} className="grid size-6 place-items-center rounded-full hover:bg-panel">
            <Plus className="size-3" aria-hidden />
          </button>
        </span>
      </div>
      {queue.length > 0 && (
        <div className="mt-2 border-t border-line pt-2">
          <p className="flex items-center gap-1.5 text-[12.5px] font-medium">
            <Clock3 className="size-3.5 text-muted" aria-hidden /> in coda: {queue.length}
          </p>
          <ol className="mt-1 space-y-0.5">
            {queue.map((e, i) => {
              const b = s.bots.find((x) => x.id === e.botId)
              return (
                <li key={e.id} className="item-enter group/q flex items-center gap-2 rounded-lg py-1 text-[13px]">
                  <span className="w-4 text-right text-muted tabular-nums">{i + 1}</span>
                  {b && <BotGlyph bare icon={b.icon} color={b.color} className="!size-3.5" />}
                  <button type="button" onClick={() => b && s.openBot(b.id)} className="min-w-0 flex-1 truncate text-left hover:underline" title={e.draft.title}>
                    {b?.name ?? 'bot'} <span className="text-muted">· {e.draft.title}</span>
                  </button>
                  <button
                    type="button"
                    aria-label={`Togli ${b?.name} dalla coda`}
                    onClick={() => s.unqueue(project, e.id)}
                    className="grid size-5 place-items-center rounded-full text-muted opacity-0 transition-opacity group-hover/q:opacity-100 hover:bg-hover hover:text-fg focus-visible:opacity-100"
                  >
                    <X className="size-3" aria-hidden />
                  </button>
                </li>
              )
            })}
          </ol>
          <p className="mt-1 text-[11.5px] leading-4 text-muted">Partono da soli quando si libera un posto. Alza il massimo per farli partire adesso.</p>
        </div>
      )}
    </div>
  )
}

