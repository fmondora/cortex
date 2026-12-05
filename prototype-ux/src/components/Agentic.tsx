import { Children, useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  Activity,
  ArrowRight,
  Bot as BotIcon,
  Check,
  ChevronRight,
  CircleAlert,
  Clock3,
  Download,
  FileText,
  GitBranch,
  MessageSquare,
  Package,
  Plug,
  RefreshCw,
  Search,
  Sparkles,
  Square,
  SquareSlash,
  SquareTerminal,
  Store,
  Trash2,
  Webhook,
  Workflow,
  X,
} from 'lucide-react'
import * as D from '../data'
import * as A from '../agentic'
import { lastChatOf, useStore } from '../store'
import { BotGlyph } from './Bots'
import { ProjectQueue, useBot } from './BotSpace'
import { Group, JobList, Leaf } from './Sidebar'
import { PageHeader, RunningDot, Segmented } from './ui'

/*
 * La sezione Agenti: la mappa del sistema agentico «trovato» in un progetto (o nella cartella di un bot),
 * il dettaglio di un agente, il Marketplace, le pipeline e la striscia «In esecuzione ora».
 * Tutto finto: niente viene letto dal disco.
 */

const pill =
  'inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[13px] text-muted transition-colors duration-150 hover:bg-hover hover:text-fg disabled:pointer-events-none disabled:opacity-40'
const pillSolid =
  'inline-flex items-center gap-1.5 rounded-full bg-accent px-3.5 py-1.5 text-[13px] font-medium text-on-accent transition-[opacity,transform] duration-150 hover:opacity-90 active:scale-[0.98]'
const mono = 'font-mono text-[12px] text-muted'

/** Il sistema di un progetto, con i plugin installati adesso. */
export function useSystem(project: string) {
  const s = useStore()
  const inst = s.installed[project]
  return useMemo(() => A.systemOf(project, inst), [project, inst])
}

/** Un orologio per chi mostra tempi che scorrono. */
function useNow(every = 1000) {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), every)
    return () => clearInterval(t)
  }, [every])
  return now
}

/** Un percorso finto, accorciato rispetto alla radice del repo. */
const short = (path: string, root: string) => (path.startsWith(root + '/') ? path.slice(root.length + 1) : path)

/* ---------- Piccoli pezzi ---------- */

const PLAT_TONE: Record<A.Plat, string> = { claude: 'amber', codex: 'slate', qwen: 'indigo', cursor: 'teal' }

export function PlatBadge({ p }: { p: A.Plat }) {
  const c = `var(--bot-${PLAT_TONE[p]})`
  return (
    <span
      className="inline-flex items-center rounded-full px-1.5 py-px text-[10.5px] font-semibold tracking-wide"
      style={{ color: c, background: `color-mix(in oklab, ${c} 13%, transparent)` }}
    >
      {A.PLAT_LABEL[p]}
    </span>
  )
}

function Plats({ list }: { list: A.Plat[] }) {
  return (
    <span className="inline-flex flex-wrap gap-1">
      {list.map((p) => (
        <PlatBadge key={p} p={p} />
      ))}
    </span>
  )
}

const STATUS_LABEL: Record<A.RunStatus, string> = { running: 'in esecuzione', success: 'riuscita', failed: 'fallita', stopped: 'fermata' }

function StatusChip({ status }: { status: A.RunStatus }) {
  const tone =
    status === 'running'
      ? 'bg-[color-mix(in_oklab,var(--run)_14%,transparent)] text-[var(--run)]'
      : status === 'success'
        ? 'bg-[var(--add-bg)] text-[var(--add-fg)]'
        : status === 'failed'
          ? 'bg-[var(--del-bg)] text-[var(--del-fg)]'
          : 'bg-hover text-muted'
  return (
    <span className={`inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-px text-[11.5px] font-medium ${tone}`}>
      {status === 'running' && <span className="pulse-soft size-1.5 rounded-full bg-current" aria-hidden />}
      {STATUS_LABEL[status]}
    </span>
  )
}

function Bar({ value, tone = 'var(--run)' }: { value: number; tone?: string }) {
  return (
    <span className="block h-1.5 w-full overflow-hidden rounded-full bg-hover" role="progressbar" aria-valuenow={Math.round(value * 100)} aria-valuemin={0} aria-valuemax={100}>
      <span className="block h-full rounded-full transition-[width] duration-1000 ease-linear" style={{ width: `${Math.round(value * 100)}%`, background: tone }} />
    </span>
  )
}

/** Il terminale segue l'impostazione: voce a sé, o scheda Terminale dell'ultima chat. */
function useOpenTerminal() {
  const s = useStore()
  return (project: string) => {
    if (s.terminalMode === 'sidebar') return s.go({ kind: 'terminal', project })
    const c = lastChatOf(s.chats, project)
    if (c) s.go({ kind: 'chat', chatId: c.id, tab: 'terminal' })
    else s.go({ kind: 'terminal', project })
  }
}

/** Chi ha avviato: icona, nome, che tipo di fonte, e dove porta il clic. */
function useStarter() {
  const s = useStore()
  const openTerminal = useOpenTerminal()
  return (by: A.Starter, project: string): { icon: ReactNode; label: string; kind: string; go?: () => void } => {
    switch (by.type) {
      case 'bot': {
        const b = s.bots.find((x) => x.id === by.botId)
        return {
          icon: b ? <BotGlyph bare icon={b.icon} color={b.color} className="!size-3.5" /> : <BotIcon className="size-3.5" aria-hidden />,
          label: b?.name ?? by.botId,
          kind: 'bot',
          go: b ? () => s.openBot(b.id) : undefined,
        }
      }
      case 'chat': {
        const c = s.chats.find((x) => x.id === by.chatId)
        return { icon: <MessageSquare className="size-3.5" aria-hidden />, label: c ? `«${c.title}»` : 'una chat', kind: 'chat', go: c ? () => s.go({ kind: 'chat', chatId: c.id }) : undefined }
      }
      case 'terminal':
        return { icon: <SquareTerminal className="size-3.5" aria-hidden />, label: 'tu, da terminale', kind: by.cmd, go: () => openTerminal(project) }
      case 'schedule':
        return { icon: <Clock3 className="size-3.5" aria-hidden />, label: by.label, kind: 'orario' }
      case 'ci':
        return { icon: <GitBranch className="size-3.5" aria-hidden />, label: by.label, kind: 'push / CI' }
      case 'agent':
        return {
          icon: <BotIcon className="size-3.5" aria-hidden />,
          label: by.agentId,
          kind: 'un altro agente',
          go: () => s.go({ kind: 'agents', project, page: { type: 'agent', id: by.agentId } }),
        }
    }
  }
}

function StarterChip({ by, project }: { by: A.Starter; project: string }) {
  const info = useStarter()(by, project)
  const body = (
    <>
      <span className="text-muted">{info.icon}</span>
      <span className="max-w-[190px] truncate">{info.label}</span>
      <span className="text-muted/80">· {info.kind.length > 28 ? info.kind.slice(0, 27) + '…' : info.kind}</span>
    </>
  )
  const cls = 'inline-flex min-w-0 items-center gap-1.5 rounded-full border border-line bg-bg px-2 py-0.5 text-[12px]'
  return info.go ? (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation()
        info.go!()
      }}
      title={`Avviato da ${info.label}: vai alla fonte`}
      className={`${cls} transition-colors duration-150 hover:border-transparent hover:bg-hover`}
    >
      {body}
    </button>
  ) : (
    <span className={cls} title={`Avviato da ${info.label}`}>
      {body}
    </span>
  )
}

/* ---------- In esecuzione ora ---------- */

type LiveItem =
  | { kind: 'run'; run: A.LiveRun }
  | { kind: 'job'; job: D.Job }

/** Le cose in corso: giri dal vivo e Lavori. Filtri: un progetto, o un bot che le ha avviate. */
export function useLive(filter: { project?: string; botId?: string } = {}) {
  const s = useStore()
  const runs = s.runs.filter(
    (r) => r.status === 'running' && (!filter.project || r.project === filter.project) && (!filter.botId || (r.by.type === 'bot' && r.by.botId === filter.botId)),
  )
  const jobs = s.jobs.filter((j) => j.status === 'running' && (!filter.project || j.project === filter.project) && (!filter.botId || j.botId === filter.botId))
  return [...runs.map((run) => ({ kind: 'run' as const, run })), ...jobs.map((job) => ({ kind: 'job' as const, job }))] as LiveItem[]
}

function runTarget(r: A.LiveRun | { project: string; target: A.LiveRun['target']; id: string }): D.View {
  if (r.target.type === 'pipeline') return { kind: 'agents', project: r.project, page: { type: 'pipeline', id: r.target.pipelineId, run: r.id } }
  if (r.target.type === 'agent') return { kind: 'agents', project: r.project, page: { type: 'agent', id: r.target.agentId } }
  return { kind: 'agents', project: r.project }
}

const TARGET_ICON = { agent: BotIcon, pipeline: Workflow, session: SquareTerminal, job: GitBranch }

function LiveRow({ item, showProject }: { item: LiveItem; showProject?: boolean }) {
  const s = useStore()
  const now = useNow()
  const openTerminal = useOpenTerminal()
  if (item.kind === 'job') {
    const j = item.job
    const done = j.steps?.filter((x) => x.done).length ?? 0
    const total = j.steps?.length ?? 1
    const by: A.Starter | undefined = j.botId ? { type: 'bot', botId: j.botId } : undefined
    return (
      <LiveShell
        icon={TARGET_ICON.job}
        what="Lavoro"
        title={j.title}
        project={showProject ? j.project : undefined}
        onOpen={() => s.go({ kind: 'job', jobId: j.id })}
        starter={by ? <StarterChip by={by} project={j.project} /> : <span className="text-[12px] text-muted">{j.by ?? 'da una chat'}</span>}
        progress={done / total}
        time={j.when}
        step={j.steps?.find((x) => !x.done)?.label}
        onStop={() => s.stopRun(`job:${j.id}`)}
      />
    )
  }
  const r = item.run
  const sys = A.systemOf(r.project)
  const pipe = r.target.type === 'pipeline' ? sys.pipelines.find((p) => p.id === (r.target as { pipelineId: string }).pipelineId) : undefined
  const prog = A.runProgress(r, now)
  const step = pipe ? pipe.steps[Math.min(pipe.steps.length - 1, Math.floor(prog * pipe.steps.length))] : undefined
  return (
    <LiveShell
      icon={TARGET_ICON[r.target.type]}
      what={r.target.type === 'pipeline' ? `pipeline ${pipe?.kind === 'github' ? 'GitHub Actions' : 'Cortex'}` : r.target.type === 'agent' ? `agente ${r.target.agentId}` : 'sessione'}
      title={r.title}
      project={showProject ? r.project : undefined}
      onOpen={() => (r.target.type === 'session' && r.by.type === 'terminal' ? openTerminal(r.project) : s.go(runTarget(r)))}
      starter={<StarterChip by={r.by} project={r.project} />}
      progress={prog}
      time={A.elapsed(now - r.startedAt)}
      step={step}
      onStop={() => s.stopRun(r.id)}
    />
  )
}

function LiveShell({
  icon: Icon,
  what,
  title,
  project,
  onOpen,
  starter,
  progress,
  time,
  step,
  onStop,
}: {
  icon: typeof BotIcon
  what: string
  title: string
  project?: string
  onOpen(): void
  starter: ReactNode
  progress: number
  time: string
  step?: string
  onStop(): void
}) {
  return (
    <li className="item-enter group/live relative rounded-2xl border border-line bg-panel transition-shadow duration-150 hover:shadow-md">
      <div
        role="button"
        tabIndex={0}
        onClick={onOpen}
        onKeyDown={(e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), onOpen())}
        className="block w-full cursor-pointer rounded-2xl px-4 pt-3 pb-3 text-left focus-visible:outline-2 focus-visible:outline-[var(--ring)]"
      >
        <span className="flex items-center gap-2 pr-20">
          <span className="grid size-7 shrink-0 place-items-center rounded-full bg-[color-mix(in_oklab,var(--run)_13%,transparent)]">
            <Icon className="size-3.5 text-[var(--run)]" aria-hidden />
          </span>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[14.5px] font-medium">{title}</span>
            <span className="block truncate text-[12px] text-muted">
              {project ? `${project} · ` : ''}
              {what}
              {step ? ` · ${step}` : ''}
            </span>
          </span>
        </span>
        <span className="mt-2.5 flex items-center gap-2">
          <span className="min-w-0 flex-1">{starter}</span>
          <span className="shrink-0 text-[12px] text-muted tabular-nums">{time}</span>
        </span>
        <span className="mt-2 block">
          <Bar value={progress} />
        </span>
      </div>
      <button
        type="button"
        onClick={onStop}
        aria-label={`Ferma: ${title}`}
        className="absolute top-3 right-3 inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[12px] text-muted transition-colors duration-150 hover:bg-[var(--del-bg)] hover:text-[var(--del-fg)]"
      >
        <Square className="size-3 fill-current" aria-hidden /> Ferma
      </button>
    </li>
  )
}

/** La striscia «In esecuzione ora». Sotto, la coda del progetto (se c'è un progetto). */
export function RunningStrip({ project, botId, showProject, withQueue = true }: { project?: string; botId?: string; showProject?: boolean; withQueue?: boolean }) {
  const items = useLive({ project, botId })
  const s = useStore()
  const queued = project ? (s.queue[project]?.length ?? 0) : 0
  return (
    <section aria-label="In esecuzione ora" className="rounded-3xl border border-line bg-[color-mix(in_oklab,var(--run)_5%,var(--bg))] p-4">
      <div className="mb-3 flex items-center gap-2 px-1">
        <Activity className="size-4 text-[var(--run)]" aria-hidden />
        <h2 className="text-[15px] font-semibold tracking-tight">In esecuzione ora</h2>
        <span className="rounded-full bg-panel px-2 py-px text-[12px] font-medium tabular-nums">{items.length}</span>
        {queued > 0 && <span className="text-[12.5px] text-muted">· in coda: {queued}</span>}
        <span className="flex-1" />
        <span className="hidden text-[12px] text-muted sm:inline">clic: il giro · chip: chi l'ha avviato</span>
      </div>
      {items.length === 0 ? (
        <p className="px-1 pb-1 text-[13.5px] text-muted">Niente in corso. I giri finiti restano tra i giri recenti di agenti e pipeline.</p>
      ) : (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-2.5">
          {items.map((it) => (
            <LiveRow key={it.kind === 'run' ? it.run.id : it.job.id} item={it} showProject={showProject} />
          ))}
        </ul>
      )}
      {project && withQueue && !D.botIdOf(project) && (
        <div className="mt-3 max-w-[420px] [&>div]:mx-0">
          <ProjectQueue project={project} />
        </div>
      )}
    </section>
  )
}

/** In cima alle Attenzioni: c'è qualcosa in corso, e si vede chi. */
export function RunningBanner() {
  const s = useStore()
  const items = useLive()
  const starter = useStarter()
  if (items.length === 0) return null
  const who = items.slice(0, 4).map((it) => (it.kind === 'run' ? starter(it.run.by, it.run.project).label : (it.job.by ?? 'Lavoro')))
  return (
    <button
      type="button"
      onClick={() => s.go({ kind: 'running' })}
      className="group mt-6 flex w-full items-center gap-3 rounded-2xl border border-line bg-[color-mix(in_oklab,var(--run)_6%,var(--panel))] px-4 py-3 text-left transition-shadow duration-150 hover:shadow-sm"
    >
      <RunningDot label="in corso" />
      <span className="min-w-0 flex-1">
        <span className="block text-[14.5px] font-medium">
          In esecuzione ora: {items.length} {items.length === 1 ? 'cosa' : 'cose'}
        </span>
        <span className="block truncate text-[13px] text-muted">
          {who.join(' · ')}
          {items.length > 4 ? ` e altri ${items.length - 4}` : ''}
        </span>
      </span>
      <span className="text-[13px] text-muted group-hover:text-fg">Vedi chi</span>
      <ChevronRight className="size-4 text-muted transition-transform duration-150 group-hover:translate-x-0.5" aria-hidden />
    </button>
  )
}

/** La vista globale: tutto ciò che è in corso, progetto per progetto, con le code. */
export function RunningView() {
  const s = useStore()
  const all = useLive()
  return (
    <div className="flex h-full flex-col">
      <PageHeader left="In esecuzione ora · tutti i progetti" />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[1080px] px-8 pt-6 pb-24">
          <h1 className="text-[28px] font-semibold tracking-tight">In esecuzione ora</h1>
          <p className="mt-2 text-[16px] leading-7 text-muted">
            {all.length === 0 ? 'Niente in corso.' : `${all.length} cose in corso. Per ognuna: chi l'ha avviata e da quanto gira.`} Le code dei progetti sono sotto ciascuno.
          </p>
          <div className="mt-8 space-y-6">
            {s.projects.map((p) => {
              const n = all.filter((it) => (it.kind === 'run' ? it.run.project : it.job.project) === p.id).length
              const q = s.queue[p.id]?.length ?? 0
              if (!n && !q) return null
              return (
                <div key={p.id}>
                  <button
                    type="button"
                    onClick={() => s.go({ kind: 'agents', project: p.id })}
                    className="mb-2 flex items-center gap-2 rounded-lg px-1 text-[13px] font-semibold tracking-[0.06em] text-muted uppercase hover:text-fg"
                  >
                    {p.name} <ArrowRight className="size-3.5" aria-hidden />
                  </button>
                  <RunningStrip project={p.id} />
                </div>
              )
            })}
          </div>
        </div>
      </div>
    </div>
  )
}

/* ---------- Intestazione e briciole ---------- */

function AgentsHeader({ project, crumbs }: { project: string; crumbs: { label: string; view?: D.View }[] }) {
  const s = useStore()
  const bot = useBot(project)
  const name = bot ? bot.name : project
  const all = [{ label: bot ? `bot / ${name}` : name }, { label: 'Agenti', view: { kind: 'agents', project } as D.View }, ...crumbs]
  return (
    <PageHeader
      left={
        <nav aria-label="Percorso" className="flex min-w-0 items-center gap-1">
          {all.map((c, i) => (
            <span key={i} className="flex min-w-0 items-center gap-1">
              {i > 0 && <ChevronRight className="size-3.5 shrink-0" aria-hidden />}
              {c.view && i < all.length - 1 ? (
                <button type="button" onClick={() => s.go(c.view!)} className="truncate hover:text-fg hover:underline">
                  {c.label}
                </button>
              ) : (
                <span className={`truncate ${i === all.length - 1 ? 'text-fg' : ''}`}>{c.label}</span>
              )}
            </span>
          ))}
        </nav>
      }
      right={
        !bot && (
          <button type="button" onClick={() => s.go({ kind: 'agents', project, page: { type: 'market' } })} className={pill}>
            <Store className="size-3.5" aria-hidden /> Marketplace
          </button>
        )
      }
    />
  )
}

/* ---------- Instradamento ---------- */

export function AgentsView({ project, page }: { project: string; page?: D.AgentsPage }) {
  const bot = useBot(project)
  if (bot) return <BotFolderMap bot={bot} />
  if (!page) return <SystemMap project={project} />
  if (page.type === 'agent') return <AgentDetail project={project} id={page.id} />
  if (page.type === 'market') return <MarketView project={project} market={page.market} plugin={page.plugin} />
  return <PipelineView project={project} id={page.id} run={page.run} />
}

function Scroll({ children, wide }: { children: ReactNode; wide?: boolean }) {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className={`mx-auto w-full ${wide ? 'max-w-[1120px]' : 'max-w-[900px]'} px-8 pt-6 pb-24`}>{children}</div>
    </div>
  )
}

/* ---------- 1. Panoramica: il sistema scoperto ---------- */

function SystemMap({ project }: { project: string }) {
  const s = useStore()
  const sys = useSystem(project)
  const found = A.hasSystem(sys)
  const plats = A.platsOf(sys)
  const installed = s.installed[project] ?? {}
  const plugs = A.PLUGINS.filter((p) => installed[p.id])
  const toAgent = (id: string) => s.go({ kind: 'agents', project, page: { type: 'agent', id } })
  const toPlugin = (id: string) => {
    const p = A.pluginById(id)
    s.go({ kind: 'agents', project, page: { type: 'market', market: p?.market, plugin: id } })
  }
  const missing = [
    !sys.instructions.length && 'Istruzioni',
    !sys.agents.length && 'Agenti',
    !sys.commands.length && 'Comandi',
    !sys.skills.length && 'Skill',
    !sys.hooks.length && 'Hook',
    !sys.mcp.length && 'Server MCP',
    !sys.pipelines.length && 'Pipeline',
  ].filter(Boolean) as string[]

  return (
    <div className="flex h-full flex-col">
      <AgentsHeader project={project} crumbs={[]} />
      <Scroll wide>
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div>
            <h1 className="text-[28px] font-semibold tracking-tight">Il sistema agentico di {project}</h1>
            <p className="mt-1 text-[14.5px] text-muted">
              Trovato in <span className="font-mono text-[13px] text-fg">{sys.root}/</span>
              {found ? ' · istruzioni, agenti, strumenti e pipeline, con il file da cui vengono.' : ''}
            </p>
          </div>
          {plats.length > 0 && <Plats list={plats} />}
        </div>

        <div className="mt-6">
          <RunningStrip project={project} />
        </div>

        {!found ? (
          <div className="view-enter mx-auto mt-16 max-w-[460px] pb-10 text-center">
            <span className="mx-auto grid size-14 place-items-center rounded-full bg-hover">
              <Sparkles className="size-6 text-muted" aria-hidden />
            </span>
            <p className="mt-5 text-[20px] font-medium tracking-tight">Nessun sistema agentico trovato</p>
            <p className="mt-2 text-[15px] leading-7 text-muted">
              Qui non ci sono istruzioni, agenti né pipeline. Aggiungi un <span className="font-mono text-[13.5px] text-fg">CLAUDE.md</span> o un agente in{' '}
              <span className="font-mono text-[13.5px] text-fg">.claude/agents/</span>, e comparirà in questa mappa.
            </p>
            <button type="button" onClick={() => s.go({ kind: 'agents', project, page: { type: 'market' } })} className={`${pill} mt-5`}>
              <Store className="size-3.5" aria-hidden /> Oppure sfoglia il Marketplace
            </button>
          </div>
        ) : (
          <>
            <div className="mt-6 grid grid-cols-[repeat(auto-fill,minmax(330px,1fr))] gap-3">
              {sys.instructions.length > 0 && (
                <MapCard icon={FileText} title="Istruzioni" count={sys.instructions.length} sources={['CLAUDE.md', 'AGENTS.md', '.cursor/rules/']} plats={A.platsOf({ ...sys, agents: [], commands: [], skills: [], mcp: [] })}>
                  {sys.instructions.map((i) => (
                    <Row key={i.id} title={i.name} sub={i.summary} path={short(i.path, sys.root)} plats={i.plats} tag={i.nested ? 'annidato' : `${i.lines} righe`} />
                  ))}
                </MapCard>
              )}
              {sys.agents.length > 0 && (
                <MapCard icon={BotIcon} title="Agenti" count={sys.agents.length} sources={['.claude/agents/', '.codex/agents/', '.qwen/agents/']} plats={[...new Set(sys.agents.flatMap((a) => a.plats))]}>
                  {sys.agents.map((a) => (
                    <Row
                      key={a.id}
                      title={a.name}
                      sub={a.description}
                      path={a.plugin ? `plugin ${a.plugin}` : short(a.path, sys.root)}
                      plats={a.plats}
                      tag={a.model}
                      live={s.runs.some((r) => r.project === project && r.status === 'running' && r.target.type === 'agent' && r.target.agentId === a.id)}
                      onClick={() => toAgent(a.id)}
                    />
                  ))}
                </MapCard>
              )}
              {sys.commands.length > 0 && (
                <MapCard icon={SquareSlash} title="Comandi" count={sys.commands.length} sources={['.claude/commands/', 'plugin']}>
                  {sys.commands.map((c) => (
                    <Row key={c.id} title={`/${c.name}`} sub={c.description} path={c.plugin ? `plugin ${c.plugin}` : short(c.path, sys.root)} onClick={c.plugin ? () => toPlugin(c.plugin!) : undefined} />
                  ))}
                </MapCard>
              )}
              {sys.skills.length > 0 && (
                <MapCard icon={Sparkles} title="Skill" count={sys.skills.length} sources={['.claude/skills/', 'skill dei plugin']} plats={[...new Set(sys.skills.flatMap((x) => x.plats))]}>
                  {sys.skills.map((x) => (
                    <Row key={x.id} title={x.name} sub={x.description} path={x.plugin ? `plugin ${x.plugin}` : short(x.path, sys.root)} plats={x.plats} onClick={x.plugin ? () => toPlugin(x.plugin!) : undefined} />
                  ))}
                </MapCard>
              )}
              {sys.hooks.length > 0 && (
                <MapCard icon={Webhook} title="Hook" count={sys.hooks.length} sources={['.claude/settings.json']} plats={['claude']}>
                  {sys.hooks.map((h) => (
                    <li key={h.id} className="rounded-xl px-3 py-2">
                      <span className="flex items-center gap-2 text-[13.5px]">
                        <span className="font-medium">{h.event}</span>
                        {h.matcher && <span className="rounded-md bg-hover px-1.5 font-mono text-[11.5px]">{h.matcher}</span>}
                      </span>
                      <span className={`mt-0.5 block truncate ${mono} text-fg/80`}>$ {h.command}</span>
                    </li>
                  ))}
                </MapCard>
              )}
              {sys.mcp.length > 0 && (
                <MapCard icon={Plug} title="Server MCP" count={sys.mcp.length} sources={['.mcp.json', 'plugin']} plats={[...new Set(sys.mcp.flatMap((m) => m.plats))]}>
                  {sys.mcp.map((m) => (
                    <McpRow key={m.id} m={m} root={sys.root} />
                  ))}
                </MapCard>
              )}
              <MapCard
                icon={Package}
                title="Plugin e Marketplace"
                count={plugs.length}
                sources={[sys.marketplaceFile ? '.claude-plugin/marketplace.json' : 'nessun marketplace nel repo', `${A.marketsFor(sys).length} marketplace`]}
                action={
                  <button type="button" onClick={() => s.go({ kind: 'agents', project, page: { type: 'market' } })} className={pill}>
                    <Store className="size-3.5" aria-hidden /> Apri il Marketplace
                  </button>
                }
              >
                {plugs.length === 0 && <li className="px-3 py-2 text-[13px] text-muted">Nessun plugin installato.</li>}
                {plugs.map((p) => {
                  const v = installed[p.id]
                  return (
                    <Row
                      key={p.id}
                      title={p.name}
                      sub={p.description}
                      path={`marketplace ${p.market} · v${v}`}
                      tag={v !== p.version ? `aggiornamento ${p.version}` : undefined}
                      tagTone={v !== p.version ? 'accent' : undefined}
                      onClick={() => toPlugin(p.id)}
                    />
                  )
                })}
              </MapCard>
              {sys.pipelines.length > 0 && (
                <MapCard icon={Workflow} title="Pipeline" count={sys.pipelines.length} sources={['.github/workflows/', '.cortex/pipelines/']}>
                  {sys.pipelines.map((p) => (
                    <PipelineRow key={p.id} project={project} p={p} root={sys.root} />
                  ))}
                </MapCard>
              )}
            </div>
            {missing.length > 0 && <p className="mt-4 px-1 text-[13px] text-muted">Non trovati in questo repo: {missing.join(', ')}.</p>}
          </>
        )}
      </Scroll>
    </div>
  )
}

function MapCard({
  icon: Icon,
  title,
  count,
  sources,
  plats,
  action,
  children,
}: {
  icon: typeof BotIcon
  title: string
  count: number
  sources: string[]
  plats?: A.Plat[]
  action?: ReactNode
  children: ReactNode
}) {
  const [all, setAll] = useState(false)
  const list = Children.toArray(children)
  const shown = all ? list : list.slice(0, 5)
  return (
    <section className="item-enter flex flex-col rounded-3xl border border-line bg-panel p-4">
      <div className="flex items-start gap-3 px-1">
        <span className="grid size-9 shrink-0 place-items-center rounded-2xl bg-hover">
          <Icon className="size-4 text-accent" aria-hidden />
        </span>
        <div className="min-w-0 flex-1">
          <h2 className="flex items-center gap-2 text-[15.5px] font-semibold tracking-tight">
            {title}
            <span className="rounded-full bg-hover px-2 py-px text-[12px] font-medium tabular-nums">{count}</span>
          </h2>
          <p className="truncate font-mono text-[11.5px] text-muted" title={sources.join(' · ')}>
            {sources.join(' · ')}
          </p>
        </div>
        {plats && plats.length > 0 && <Plats list={plats} />}
      </div>
      <ul className="mt-2 flex-1">{shown}</ul>
      {(list.length > 5 || action) && (
        <div className="mt-1 flex items-center justify-between gap-2 border-t border-line pt-2">
          {list.length > 5 ? (
            <button type="button" onClick={() => setAll((x) => !x)} className={pill}>
              {all ? 'Meno' : `Altri ${list.length - 5}`}
            </button>
          ) : (
            <span />
          )}
          {action}
        </div>
      )}
    </section>
  )
}

function Row({
  title,
  sub,
  path,
  plats,
  tag,
  tagTone,
  live,
  onClick,
}: {
  title: string
  sub?: string
  path?: string
  plats?: A.Plat[]
  tag?: string
  tagTone?: 'accent'
  live?: boolean
  onClick?: () => void
}) {
  const body = (
    <>
      <span className="flex items-center gap-2">
        <span className="min-w-0 truncate text-[14px] font-medium">{title}</span>
        {live && <RunningDot label="in esecuzione adesso" />}
        <span className="flex-1" />
        {plats && plats.length > 0 && <Plats list={plats} />}
        {tag && (
          <span className={`shrink-0 rounded-full px-1.5 py-px text-[11px] ${tagTone === 'accent' ? 'bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] font-medium text-accent' : 'bg-hover text-muted'}`}>
            {tag}
          </span>
        )}
      </span>
      {sub && <span className="block truncate text-[12.5px] text-muted">{sub}</span>}
      {path && <span className={`block truncate ${mono} text-[11.5px] opacity-80`}>{path}</span>}
    </>
  )
  return (
    <li>
      {onClick ? (
        <button type="button" onClick={onClick} className="block w-full rounded-xl px-3 py-2 text-left transition-colors duration-150 hover:bg-hover">
          {body}
        </button>
      ) : (
        <div className="rounded-xl px-3 py-2">{body}</div>
      )}
    </li>
  )
}

function McpRow({ m, root }: { m: A.McpServer; root: string }) {
  const [open, setOpen] = useState(m.status === 'error')
  return (
    <li>
      <button type="button" aria-expanded={open} onClick={() => setOpen((o) => !o)} className="block w-full rounded-xl px-3 py-2 text-left transition-colors duration-150 hover:bg-hover">
        <span className="flex items-center gap-2">
          <span className={`size-2 shrink-0 rounded-full ${m.status === 'connected' ? 'bg-[var(--run)]' : 'bg-[var(--del-fg)]'}`} aria-hidden />
          <span className="min-w-0 truncate text-[14px] font-medium">{m.name}</span>
          <span className={`text-[12px] ${m.status === 'connected' ? 'text-muted' : 'font-medium text-[var(--del-fg)]'}`}>{m.status === 'connected' ? 'connesso' : 'errore'}</span>
          <span className="flex-1" />
          <span className="text-[11.5px] text-muted">
            {m.tools.length} strumenti · {m.transport}
          </span>
        </span>
        <span className={`block truncate ${mono} text-[11.5px] opacity-80`}>{m.plugin ? `plugin ${m.plugin}` : short(m.path, root)}</span>
      </button>
      {open && (
        <div className="fade-in px-3 pb-2">
          {m.error && (
            <p className="mb-1.5 flex items-start gap-1.5 rounded-lg bg-[var(--del-bg)] px-2.5 py-1.5 text-[12.5px] text-[var(--del-fg)]">
              <CircleAlert className="mt-0.5 size-3.5 shrink-0" aria-hidden /> {m.error}
            </p>
          )}
          <p className={`${mono} mb-1.5 truncate`}>$ {m.command}</p>
          <div className="flex flex-wrap gap-1">
            {m.tools.map((t) => (
              <span key={t} className={`rounded-md bg-hover px-1.5 py-px font-mono text-[11.5px] ${m.status === 'error' ? 'text-muted line-through' : ''}`}>
                {t}
              </span>
            ))}
          </div>
        </div>
      )}
    </li>
  )
}

/** Lo stato di una pipeline: il giro dal vivo se c'è, altrimenti l'ultimo. */
function usePipelineState(project: string, p: A.Pipeline) {
  const s = useStore()
  const live = s.runs.filter((r) => r.project === project && r.target.type === 'pipeline' && r.target.pipelineId === p.id)
  const running = live.find((r) => r.status === 'running')
  const past = [...live.filter((r) => r.status !== 'running').map(A.asPast), ...p.runs].sort((a, b) => b.at - a.at)
  return { running, past, live }
}

function PipelineRow({ project, p, root }: { project: string; p: A.Pipeline; root: string }) {
  const s = useStore()
  const now = useNow()
  const { running, past } = usePipelineState(project, p)
  const last = past[0]
  return (
    <li>
      <button
        type="button"
        onClick={() => s.go({ kind: 'agents', project, page: { type: 'pipeline', id: p.id, run: running?.id } })}
        className="block w-full rounded-xl px-3 py-2 text-left transition-colors duration-150 hover:bg-hover"
      >
        <span className="flex items-center gap-2">
          <span className="min-w-0 truncate text-[14px] font-medium">{p.name}</span>
          <span className="rounded-full bg-hover px-1.5 py-px text-[11px] text-muted">{p.kind === 'github' ? 'GitHub Actions' : 'Cortex'}</span>
          <span className="flex-1" />
          {running ? <StatusChip status="running" /> : last && <StatusChip status={last.status} />}
        </span>
        <span className="block truncate text-[12.5px] text-muted">
          {p.trigger} · {p.steps.length} passi
        </span>
        {running ? (
          <span className="mt-1.5 block">
            <Bar value={A.runProgress(running, now)} />
          </span>
        ) : (
          <span className={`block truncate ${mono} text-[11.5px] opacity-80`}>{short(p.path, root)}</span>
        )}
      </button>
    </li>
  )
}

/* ---------- 2. Dettaglio di un agente ---------- */

function AgentDetail({ project, id }: { project: string; id: string }) {
  const s = useStore()
  const sys = useSystem(project)
  const a = sys.agents.find((x) => x.id === id)
  const key = `${project}:${id}`
  const original = a ? A.rawOf(a) : ''
  const raw = s.agentRaw[key] ?? original
  const fields = A.parseRaw(raw)
  const [q, setQ] = useState('')
  const starter = useStarter()
  const now = useNow()
  if (!a)
    return (
      <div className="flex h-full flex-col">
        <AgentsHeader project={project} crumbs={[{ label: id }]} />
        <Scroll>
          <p className="mt-10 text-center text-muted">Questo agente non c'è più (forse il plugin è stato rimosso).</p>
        </Scroll>
      </div>
    )
  const plugin = A.pluginById(a.plugin)
  const market = plugin ? A.MARKETS.find((m) => m.id === plugin.market) : undefined
  const needle = q.trim().toLowerCase()
  const memories = a.memories.filter((m) => !needle || m.text.toLowerCase().includes(needle))
  const live = s.runs.filter((r) => r.project === project && r.target.type === 'agent' && r.target.agentId === a.id)
  const runs = [...live.filter((r) => r.status !== 'running').map(A.asPast), ...a.runs].sort((x, y) => y.at - x.at)
  const runningNow = live.filter((r) => r.status === 'running')
  const edited = raw !== original
  const description = fields.description ?? a.description
  const tools = (fields.tools ?? a.tools.join(', ')).split(',').map((t) => t.trim()).filter(Boolean)

  return (
    <div className="flex h-full flex-col">
      <AgentsHeader project={project} crumbs={[{ label: fields.name ?? a.name }]} />
      <Scroll wide>
        <div className="flex flex-wrap items-start gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-hover">
            <BotIcon className="size-5 text-accent" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h1 className="flex flex-wrap items-center gap-2 text-[26px] font-semibold tracking-tight">
              {fields.name ?? a.name}
              <Plats list={a.plats} />
              {runningNow.length > 0 && <StatusChip status="running" />}
            </h1>
            <p className="mt-1 text-[15px] leading-7 text-muted">{description}</p>
            <p className={`${mono} mt-0.5`}>{a.path}</p>
          </div>
        </div>

        {runningNow.length > 0 && (
          <ul className="mt-5 grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-2.5">
            {runningNow.map((r) => (
              <LiveRow key={r.id} item={{ kind: 'run', run: r }} />
            ))}
          </ul>
        )}

        {/* Configurazione: i campi a sinistra, il file grezzo (modificabile) a destra. */}
        <Block title="Configurazione" hint={edited ? 'Modificato a mano · solo in memoria' : 'Il frontmatter, letto dal file. Modifica il file a destra: i campi si aggiornano.'}>
          <div className="grid gap-3 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
            <dl className="rounded-2xl border border-line bg-panel px-4 py-2">
              <Field k="nome" v={fields.name ?? a.name} />
              <Field k="descrizione" v={description} />
              <Field k="modello" v={fields.model ?? a.model} />
              <Field
                k="strumenti consentiti"
                v={
                  <span className="flex flex-wrap gap-1">
                    {tools.map((t) => (
                      <span key={t} className="rounded-md bg-hover px-1.5 py-px font-mono text-[11.5px]">
                        {t}
                      </span>
                    ))}
                  </span>
                }
              />
              <Field k="permessi" v={fields.permissionMode ?? fields.approval_policy ?? a.permission} />
              <Field k="memoria" v={fields.memory ? (fields.memory === 'project' ? 'di progetto' : 'dell\'utente') : 'nessuna'} last />
            </dl>
            <div className="flex flex-col rounded-2xl border border-line bg-term">
              <div className="flex items-center gap-2 border-b border-line px-4 py-2">
                <span className={`${mono} min-w-0 flex-1 truncate`}>{a.path.split('/').pop()}</span>
                {edited && (
                  <button type="button" onClick={() => s.setAgentRaw(key)} className={pill}>
                    Ripristina
                  </button>
                )}
              </div>
              <textarea
                value={raw}
                onChange={(e) => s.setAgentRaw(key, e.target.value)}
                spellCheck={false}
                aria-label={`File grezzo di ${a.name}`}
                className="min-h-[260px] flex-1 resize-y bg-transparent px-4 py-3 font-mono text-[12.5px] leading-6 focus:outline-none"
              />
            </div>
          </div>
        </Block>

        <div className="grid gap-x-6 lg:grid-cols-2">
          <Block title="Provenienza">
            <div className="rounded-2xl border border-line bg-panel px-4 py-3.5">
              {plugin && market ? (
                <>
                  <p className="text-[14.5px]">
                    Dal plugin <span className="font-medium">{plugin.name}</span> del marketplace <span className="font-medium">{market.name}</span>
                  </p>
                  <p className={`${mono} mt-0.5`}>{market.source}</p>
                  <button
                    type="button"
                    onClick={() => s.go({ kind: 'agents', project, page: { type: 'market', market: market.id, plugin: plugin.id } })}
                    className={`${pill} mt-2 -ml-3`}
                  >
                    <Store className="size-3.5" aria-hidden /> Vedi nel Marketplace
                  </button>
                </>
              ) : (
                <>
                  <p className="text-[14.5px]">File nel repo</p>
                  <p className={`${mono} mt-0.5`}>{short(a.path, sys.root)}</p>
                  <p className="mt-1 text-[12.5px] text-muted">Nessun plugin: si modifica qui, si versiona con il codice.</p>
                </>
              )}
            </div>
          </Block>
          <Block title={`Usato da · ${a.usedBy.length}`}>
            <ul className="rounded-2xl border border-line bg-panel p-1.5">
              {a.usedBy.length === 0 && <li className="px-3 py-2 text-[13.5px] text-muted">Nessuno lo invoca, per ora.</li>}
              {a.usedBy.map((u, i) => (
                <UsedByRow key={i} u={u} project={project} />
              ))}
            </ul>
          </Block>
        </div>

        <Block
          title={`Memorie · ${a.memories.length}`}
          hint={a.memories.length ? `In ${[...new Set(a.memories.map((m) => m.path))].join(', ')}` : undefined}
          action={
            a.memories.length > 0 && (
              <label className="flex items-center gap-2 rounded-full border border-line bg-panel px-3 py-1">
                <Search className="size-3.5 text-muted" aria-hidden />
                <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Cerca nelle memorie…" aria-label="Cerca nelle memorie" className="w-44 bg-transparent text-[13px] focus:outline-none" />
                {q && (
                  <button type="button" onClick={() => setQ('')} aria-label="Pulisci la ricerca">
                    <X className="size-3 text-muted" aria-hidden />
                  </button>
                )}
              </label>
            )
          }
        >
          {a.memories.length === 0 ? (
            <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">Nessuna memoria: questo agente riparte da zero a ogni giro.</p>
          ) : (
            <ul className="space-y-1.5">
              {memories.length === 0 && <li className="px-1 text-[13.5px] text-muted">Nessuna memoria contiene «{q}».</li>}
              {memories.map((m) => (
                <li key={m.id} className="item-enter flex items-baseline gap-3 rounded-2xl border border-line bg-panel px-4 py-2.5">
                  <span className="w-24 shrink-0 text-[12.5px] text-muted tabular-nums">{D.relDay(m.at)}</span>
                  <span className="min-w-0 flex-1 text-[14px] leading-6">{highlight(m.text, needle)}</span>
                </li>
              ))}
            </ul>
          )}
        </Block>

        <Block title="Giri recenti">
          {runs.length === 0 ? (
            <p className="text-[13.5px] text-muted">Ancora nessun giro.</p>
          ) : (
            <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
              {runs.map((r) => {
                const st = starter(r.by, project)
                return (
                  <li key={r.id} className="flex items-center gap-3 px-4 py-2.5 text-[13.5px]">
                    <StatusChip status={r.status} />
                    <span className="min-w-0 flex-1 truncate">{r.title ?? 'giro'}</span>
                    <StarterChip by={r.by} project={project} />
                    <span className="w-20 shrink-0 text-right text-[12.5px] text-muted tabular-nums" title={st.label}>
                      {A.elapsed(r.ms)}
                    </span>
                    <span className="w-28 shrink-0 text-right text-[12.5px] text-muted">{now - r.at < 60_000 ? 'adesso' : `${D.relDay(r.at)}, ${D.clock(r.at)}`}</span>
                  </li>
                )
              })}
            </ul>
          )}
        </Block>
      </Scroll>
    </div>
  )
}

function highlight(text: string, needle: string) {
  if (!needle) return text
  const i = text.toLowerCase().indexOf(needle)
  if (i < 0) return text
  return (
    <>
      {text.slice(0, i)}
      <mark className="rounded bg-[color-mix(in_oklab,var(--accent)_22%,transparent)] px-0.5 text-fg">{text.slice(i, i + needle.length)}</mark>
      {text.slice(i + needle.length)}
    </>
  )
}

function Block({ title, hint, action, children }: { title: string; hint?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="mt-8">
      <div className="mb-2.5 flex items-center justify-between gap-3">
        <h2 className="text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">{title}</h2>
        {action}
      </div>
      {hint && <p className="-mt-1 mb-3 truncate text-[13px] text-muted">{hint}</p>}
      {children}
    </section>
  )
}

function Field({ k, v, last }: { k: string; v: ReactNode; last?: boolean }) {
  return (
    <div className={`grid grid-cols-[130px_1fr] gap-3 py-2 ${last ? '' : 'border-b border-line'}`}>
      <dt className="text-[12.5px] text-muted">{k}</dt>
      <dd className="min-w-0 text-[13.5px]">{v}</dd>
    </div>
  )
}

function UsedByRow({ u, project }: { u: A.UsedBy; project: string }) {
  const s = useStore()
  const sys = useSystem(project)
  let icon: ReactNode = <BotIcon className="size-4 text-muted" aria-hidden />
  let label = ''
  let kind = ''
  let go: (() => void) | undefined
  if (u.type === 'bot') {
    const b = s.bots.find((x) => x.id === u.botId)
    icon = b ? <BotGlyph icon={b.icon} color={b.color} size="sm" round /> : icon
    label = b?.name ?? u.botId
    kind = 'bot'
    go = b ? () => s.openBot(b.id) : undefined
  } else if (u.type === 'chat') {
    const c = s.chats.find((x) => x.id === u.chatId)
    icon = <MessageSquare className="size-4 text-muted" aria-hidden />
    label = c ? `«${c.title}»` : 'una chat'
    kind = 'chat'
    go = c ? () => s.go({ kind: 'chat', chatId: c.id }) : undefined
  } else if (u.type === 'pipeline') {
    const p = sys.pipelines.find((x) => x.id === u.pipelineId)
    icon = <Workflow className="size-4 text-muted" aria-hidden />
    label = p?.name ?? u.pipelineId
    kind = 'pipeline'
    go = () => s.go({ kind: 'agents', project, page: { type: 'pipeline', id: u.pipelineId } })
  } else {
    label = u.agentId
    kind = 'agente'
    go = () => s.go({ kind: 'agents', project, page: { type: 'agent', id: u.agentId } })
  }
  return (
    <li>
      <button type="button" disabled={!go} onClick={go} className="flex w-full items-center gap-3 rounded-xl px-2.5 py-1.5 text-left transition-colors duration-150 hover:bg-hover disabled:pointer-events-none">
        <span className="grid size-9 shrink-0 place-items-center">{icon}</span>
        <span className="min-w-0 flex-1 truncate text-[14px]">{label}</span>
        <span className="text-[12px] text-muted">{kind}</span>
        {go && <ChevronRight className="size-3.5 text-muted" aria-hidden />}
      </button>
    </li>
  )
}

/* ---------- 3. Marketplace ---------- */

type MarketFilter = 'all' | 'installed' | 'available'

function MarketView({ project, market, plugin }: { project: string; market?: string; plugin?: string }) {
  const s = useStore()
  const sys = useSystem(project)
  const markets = A.marketsFor(sys)
  const installed = s.installed[project] ?? {}
  const [filter, setFilter] = useState<MarketFilter>('all')
  const inMarket = A.PLUGINS.filter((p) => markets.some((m) => m.id === p.market) && (!market || p.market === market))
  const list = inMarket.filter((p) => (filter === 'all' ? true : filter === 'installed' ? !!installed[p.id] : !installed[p.id]))
  const pick = (m?: string) => s.go({ kind: 'agents', project, page: { type: 'market', market: m } })
  const updates = A.PLUGINS.filter((p) => installed[p.id] && installed[p.id] !== p.version).length

  return (
    <div className="flex h-full flex-col">
      <AgentsHeader project={project} crumbs={[{ label: 'Marketplace' }]} />
      <Scroll wide>
        <h1 className="text-[28px] font-semibold tracking-tight">Marketplace</h1>
        <p className="mt-1 text-[14.5px] text-muted">
          {markets.length} marketplace configurati per {project} · {Object.keys(installed).length} plugin installati
          {updates ? ` · ${updates} da aggiornare` : ''}. Installa, aggiorna e rimuovi restano in memoria.
        </p>

        <div className="mt-6 grid gap-6 lg:grid-cols-[260px_minmax(0,1fr)]">
          <nav aria-label="Marketplace configurati" className="space-y-1.5">
            <MarketButton active={!market} onClick={() => pick()} title="Tutti" sub={`${A.PLUGINS.filter((p) => markets.some((m) => m.id === p.market)).length} plugin`} />
            {markets.map((m) => {
              const ps = A.PLUGINS.filter((p) => p.market === m.id)
              const inst = ps.filter((p) => installed[p.id]).length
              return <MarketButton key={m.id} active={market === m.id} onClick={() => pick(m.id)} title={m.name} sub={`${ps.length} plugin · ${inst} installati`} source={m.source} />
            })}
            {!sys.marketplaceFile && (
              <p className="px-3 pt-2 text-[12.5px] leading-5 text-muted">
                Nessun marketplace locale: aggiungi <span className="font-mono">.claude-plugin/marketplace.json</span> al repo.
              </p>
            )}
          </nav>

          <div>
            <div className="mb-3 flex flex-wrap items-center gap-3">
              <Segmented<MarketFilter>
                label="Filtra i plugin"
                size="sm"
                value={filter}
                onChange={setFilter}
                options={[
                  { value: 'all', label: 'Tutti' },
                  { value: 'installed', label: `Installati · ${inMarket.filter((p) => installed[p.id]).length}` },
                  { value: 'available', label: `Disponibili · ${inMarket.filter((p) => !installed[p.id]).length}` },
                ]}
              />
              {market && <p className="min-w-0 flex-1 truncate text-[13px] text-muted">{markets.find((m) => m.id === market)?.description}</p>}
            </div>
            {list.length === 0 && <p className="rounded-2xl border border-dashed border-line px-4 py-6 text-center text-[14px] text-muted">Nessun plugin qui.</p>}
            <ul className="space-y-2.5">
              {list.map((p) => (
                <PluginCard key={p.id} p={p} project={project} version={installed[p.id]} focused={plugin === p.id} />
              ))}
            </ul>
          </div>
        </div>
      </Scroll>
    </div>
  )
}

function MarketButton({ active, onClick, title, sub, source }: { active: boolean; onClick(): void; title: string; sub: string; source?: string }) {
  return (
    <button
      type="button"
      aria-current={active ? 'page' : undefined}
      onClick={onClick}
      className={`block w-full rounded-2xl px-3.5 py-2.5 text-left transition-colors duration-150 ${active ? 'bg-active' : 'hover:bg-hover'}`}
    >
      <span className="flex items-center gap-2 text-[14.5px] font-medium">
        <Store className="size-3.5 text-muted" aria-hidden />
        {title}
      </span>
      <span className="block text-[12.5px] text-muted">{sub}</span>
      {source && <span className="block truncate font-mono text-[11px] text-muted/80">{source}</span>}
    </button>
  )
}

function PluginCard({ p, project, version, focused }: { p: A.Plugin; project: string; version?: string; focused: boolean }) {
  const s = useStore()
  const [open, setOpen] = useState(focused)
  const [busy, setBusy] = useState<string | null>(null)
  useEffect(() => {
    if (focused) setOpen(true)
  }, [focused])
  const outdated = !!version && version !== p.version
  // Un attimo di «sto installando…», poi lo stato cambia in memoria.
  const act = (action: 'install' | 'update' | 'remove') => {
    setBusy(action)
    setTimeout(() => {
      s.setPlugin(project, p.id, action)
      setBusy(null)
    }, 700)
  }
  const contents = [
    p.agents.length && `${p.agents.length} ${p.agents.length === 1 ? 'agente' : 'agenti'}`,
    p.skills.length && `${p.skills.length} skill`,
    p.commands.length && `${p.commands.length} ${p.commands.length === 1 ? 'comando' : 'comandi'}`,
    p.mcp.length && `${p.mcp.length} MCP`,
  ].filter(Boolean) as string[]
  return (
    <li className={`item-enter rounded-2xl border bg-panel transition-shadow duration-150 hover:shadow-sm ${focused ? 'border-accent' : 'border-line'}`}>
      <div className="flex items-start gap-3 px-4 py-3.5">
        <button type="button" aria-expanded={open} onClick={() => setOpen((o) => !o)} className="flex min-w-0 flex-1 items-start gap-3 text-left">
          <ChevronRight className={`mt-1 size-4 shrink-0 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden />
          <span className="min-w-0 flex-1">
            <span className="flex flex-wrap items-center gap-2">
              <span className="text-[15px] font-medium">{p.name}</span>
              <span className="rounded-full bg-hover px-1.5 py-px text-[11px] text-muted">{p.market}</span>
              {version ? (
                outdated ? (
                  <span className="rounded-full bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] px-2 py-px text-[11.5px] font-medium text-accent">
                    v{version} · aggiornamento {p.version}
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1 rounded-full bg-[var(--add-bg)] px-2 py-px text-[11.5px] font-medium text-[var(--add-fg)]">
                    <Check className="size-3" aria-hidden /> installato · v{version}
                  </span>
                )
              ) : (
                <span className="text-[12px] text-muted">v{p.version} · disponibile</span>
              )}
            </span>
            <span className="mt-0.5 block text-[13.5px] text-muted">{p.description}</span>
            <span className="mt-1 block text-[12px] text-muted/90">
              {contents.join(' · ')} · di {p.author}
            </span>
          </span>
        </button>
        <div className="flex shrink-0 items-center gap-1">
          {busy ? (
            <span className="inline-flex items-center gap-1.5 px-3 py-1.5 text-[13px] text-muted">
              <RefreshCw className="size-3.5 animate-spin" aria-hidden />
              {busy === 'install' ? 'Installo…' : busy === 'update' ? 'Aggiorno…' : 'Rimuovo…'}
            </span>
          ) : version ? (
            <>
              {outdated && (
                <button type="button" onClick={() => act('update')} className={pillSolid}>
                  <RefreshCw className="size-3.5" aria-hidden /> Aggiorna
                </button>
              )}
              <button type="button" onClick={() => act('remove')} className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}>
                <Trash2 className="size-3.5" aria-hidden /> Rimuovi
              </button>
            </>
          ) : (
            <button type="button" onClick={() => act('install')} className={pillSolid}>
              <Download className="size-3.5" aria-hidden /> Installa
            </button>
          )}
        </div>
      </div>
      {open && (
        <div className="fade-in grid gap-3 border-t border-line px-5 py-3.5 sm:grid-cols-2">
          <Contents title="Agenti" items={p.agents.map((a) => ({ name: a.name, sub: a.description, go: version ? () => s.go({ kind: 'agents', project, page: { type: 'agent', id: a.id } }) : undefined }))} />
          <Contents title="Skill" items={p.skills.map((x) => ({ name: x.name, sub: x.description }))} />
          <Contents title="Comandi" items={p.commands.map((c) => ({ name: `/${c.name}`, sub: c.description }))} />
          <Contents title="Server MCP" items={p.mcp.map((m) => ({ name: m.name, sub: `${m.tools.length} strumenti · ${m.transport}` }))} />
          {!version && <p className="text-[12.5px] text-muted sm:col-span-2">Installato, compare nella mappa di {project}: i suoi agenti nella scheda Agenti, le skill tra le Skill.</p>}
        </div>
      )}
    </li>
  )
}

function Contents({ title, items }: { title: string; items: { name: string; sub: string; go?: () => void }[] }) {
  if (!items.length) return null
  return (
    <div>
      <h3 className="mb-1 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">{title}</h3>
      <ul>
        {items.map((it) => (
          <li key={it.name}>
            {it.go ? (
              <button type="button" onClick={it.go} className="block w-full rounded-lg px-2 py-1 text-left hover:bg-hover">
                <span className="text-[13.5px] font-medium">{it.name}</span> <span className="text-[12.5px] text-muted">· {it.sub}</span>
              </button>
            ) : (
              <p className="px-2 py-1">
                <span className="text-[13.5px] font-medium">{it.name}</span> <span className="text-[12.5px] text-muted">· {it.sub}</span>
              </p>
            )}
          </li>
        ))}
      </ul>
    </div>
  )
}

/* ---------- 4. Pipeline ---------- */

type StepState = 'done' | 'running' | 'failed' | 'pending' | 'skipped'

function stepStates(n: number, run: { status: A.RunStatus; failStep?: number } | undefined, progress: number): StepState[] {
  return Array.from({ length: n }, (_, i) => {
    if (!run) return 'pending'
    if (run.status === 'running') {
      const at = Math.min(n - 1, Math.floor(progress * n))
      return i < at ? 'done' : i === at ? 'running' : 'pending'
    }
    if (run.status === 'success') return 'done'
    if (run.status === 'failed') {
      const f = run.failStep ?? n - 1
      return i < f ? 'done' : i === f ? 'failed' : 'skipped'
    }
    const at = Math.min(n - 1, Math.floor(progress * n))
    return i < at ? 'done' : 'skipped'
  })
}

function PipelineView({ project, id, run }: { project: string; id: string; run?: string }) {
  const s = useStore()
  const sys = useSystem(project)
  const now = useNow()
  const p = sys.pipelines.find((x) => x.id === id)
  const state = usePipelineState(project, p ?? { id, name: id, kind: 'cortex', path: '', trigger: '', steps: [], runs: [] })
  const liveSel = state.live.find((r) => r.id === run)
  const pastSel = state.past.find((r) => r.id === run)
  const selLive = liveSel ?? (!run ? state.running : undefined)
  const selPast = selLive ? undefined : (pastSel ?? state.past[0])
  // Guardare un giro fallito vale come «visto»: l'Attenzione si spegne.
  const watched = liveSel ?? state.live.find((r) => r.id === (selLive?.id ?? selPast?.id))
  useEffect(() => {
    if (watched && watched.status === 'failed' && !watched.acked) s.ackRun(watched.id)
  }, [watched, s])
  if (!p)
    return (
      <div className="flex h-full flex-col">
        <AgentsHeader project={project} crumbs={[{ label: id }]} />
        <Scroll>
          <p className="mt-10 text-center text-muted">Questa pipeline non c'è.</p>
        </Scroll>
      </div>
    )
  const status: A.RunStatus | undefined = selLive?.status ?? selPast?.status
  const progress = selLive ? A.runProgress(selLive, now) : selPast?.status === 'stopped' ? 0.5 : 1
  const steps = stepStates(p.steps.length, selLive ?? selPast, progress)
  const by = selLive?.by ?? selPast?.by
  const totalMs = selLive ? (selLive.status === 'running' ? now - selLive.startedAt : (selLive.endedAt ?? now) - selLive.startedAt) : (selPast?.ms ?? 0)
  const stepMs = (selLive?.ms ?? selPast?.ms ?? 0) / Math.max(1, p.steps.length)
  const runs = [...state.live.filter((r) => r.status === 'running').map((r) => ({ ...A.asPast(r), status: 'running' as A.RunStatus })), ...state.past]
  const selId = selLive?.id ?? selPast?.id
  const openRun = (rid: string) => s.go({ kind: 'agents', project, page: { type: 'pipeline', id, run: rid } })

  return (
    <div className="flex h-full flex-col">
      <AgentsHeader project={project} crumbs={[{ label: p.name }]} />
      <Scroll wide>
        <div className="flex flex-wrap items-start gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-hover">
            <Workflow className="size-5 text-accent" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h1 className="flex flex-wrap items-center gap-2 text-[26px] font-semibold tracking-tight">
              {p.name}
              <span className="rounded-full bg-hover px-2 py-0.5 text-[12px] font-medium text-muted">{p.kind === 'github' ? 'GitHub Actions' : 'pipeline Cortex'}</span>
            </h1>
            <p className="mt-1 text-[15px] text-muted">Parte con: {p.trigger}</p>
            <p className={`${mono} mt-0.5`}>{p.path}</p>
          </div>
        </div>

        <Block
          title={selLive?.status === 'running' ? 'Giro in corso' : 'Giro scelto'}
          action={
            selLive?.status === 'running' && (
              <button type="button" onClick={() => s.stopRun(selLive.id)} className={`${pill} hover:!bg-[var(--del-bg)] hover:!text-[var(--del-fg)]`}>
                <Square className="size-3 fill-current" aria-hidden /> Ferma
              </button>
            )
          }
        >
          <div className="rounded-3xl border border-line bg-panel p-5">
            <div className="mb-4 flex flex-wrap items-center gap-2.5">
              {status && <StatusChip status={status} />}
              {by && <StarterChip by={by} project={project} />}
              <span className="flex-1" />
              <span className="text-[12.5px] text-muted tabular-nums">{A.elapsed(totalMs)}</span>
            </div>
            {/* Il piccolo grafo dei passi. */}
            <ol className="flex flex-wrap items-center gap-y-3">
              {p.steps.map((label, i) => {
                const st = steps[i]
                const agent = sys.agents.find((a) => a.id === label)
                return (
                  <li key={i} className="flex items-center">
                    {i > 0 && <span className={`mx-1.5 h-px w-6 ${steps[i - 1] === 'done' ? 'bg-[var(--run)]' : 'bg-line'}`} aria-hidden />}
                    <button
                      type="button"
                      disabled={!agent}
                      onClick={() => agent && s.go({ kind: 'agents', project, page: { type: 'agent', id: agent.id } })}
                      className={`flex items-center gap-2 rounded-2xl border px-3 py-2 text-[13px] transition-colors duration-150 disabled:pointer-events-none ${STEP_CLS[st]} ${agent ? 'hover:shadow-sm' : ''}`}
                      title={agent ? `Apri l'agente ${agent.name}` : undefined}
                    >
                      <StepIcon st={st} />
                      <span className={agent ? 'font-mono' : ''}>{label}</span>
                    </button>
                  </li>
                )
              })}
            </ol>
            {selLive?.status === 'running' && (
              <div className="mt-4">
                <Bar value={progress} />
              </div>
            )}
            <pre className="mt-4 overflow-x-auto rounded-2xl bg-term px-4 py-3 font-mono text-[12px] leading-6 text-muted">
              {p.steps
                .map((label, i) => {
                  const st = steps[i]
                  const mark = st === 'done' ? '✓' : st === 'failed' ? '✗' : st === 'running' ? '…' : '·'
                  const t = st === 'done' || st === 'failed' ? ` (${A.elapsed(stepMs)})` : st === 'running' ? ' (in corso)' : st === 'skipped' ? ' (saltato)' : ''
                  const extra = st === 'failed' ? `\n    errore: ${label === 'Test' ? '2 prove fallite in ChatViewTests (finto)' : 'uscita 1 (finto)'}` : ''
                  return `${mark} ${label}${t}${extra}`
                })
                .join('\n')}
            </pre>
          </div>
        </Block>

        <Block title={`Ultimi giri · ${runs.length}`}>
          <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
            {runs.map((r) => (
              <li key={r.id}>
                <div
                  role="button"
                  tabIndex={0}
                  aria-current={r.id === selId ? 'true' : undefined}
                  onClick={() => openRun(r.id)}
                  onKeyDown={(e) => e.key === 'Enter' && openRun(r.id)}
                  className={`flex cursor-pointer items-center gap-3 px-4 py-2.5 text-[13.5px] transition-colors duration-150 ${r.id === selId ? 'bg-active' : 'hover:bg-hover'}`}
                >
                  <StatusChip status={r.status} />
                  <span className="min-w-0 flex-1 truncate">{r.title ?? p.name}</span>
                  <StarterChip by={r.by} project={project} />
                  <span className="w-24 shrink-0 text-right text-[12.5px] text-muted tabular-nums">{r.status === 'running' ? A.elapsed(now - r.at) : A.elapsed(r.ms)}</span>
                  <span className="w-28 shrink-0 text-right text-[12.5px] text-muted">{now - r.at < 90_000 ? 'adesso' : `${D.relDay(r.at)}, ${D.clock(r.at)}`}</span>
                </div>
              </li>
            ))}
          </ul>
        </Block>
      </Scroll>
    </div>
  )
}

const STEP_CLS: Record<StepState, string> = {
  done: 'border-[color-mix(in_oklab,var(--run)_35%,transparent)] bg-[color-mix(in_oklab,var(--run)_8%,transparent)]',
  running: 'border-[var(--run)] bg-panel shadow-sm',
  failed: 'border-[color-mix(in_oklab,var(--del-fg)_45%,transparent)] bg-[var(--del-bg)] text-[var(--del-fg)]',
  pending: 'border-line bg-panel text-muted',
  skipped: 'border-dashed border-line text-muted/70',
}

function StepIcon({ st }: { st: StepState }) {
  if (st === 'done') return <Check className="size-3.5 text-[var(--run)]" aria-hidden />
  if (st === 'failed') return <X className="size-3.5" aria-hidden />
  if (st === 'running') return <RunningDot label="in corso" />
  return <span className="size-1.5 rounded-full bg-current opacity-50" aria-hidden />
}

/* ---------- Cartella di un bot ---------- */

function BotFolderMap({ bot }: { bot: D.Bot }) {
  const s = useStore()
  const key = D.botKey(bot.id)
  const root = `${D.BOTS_ROOT}/${bot.slug}`
  const notes = s.notes.filter((n) => n.project === key && n.path.startsWith('istruzioni/'))
  const soulLines = bot.soul.split('\n').length
  const enabled = s.projects.filter((p) => bot.enabled[p.id])
  const go = (path: string) => s.go({ kind: 'file', project: key, path })
  const uses = enabled.map((p) => {
    const sys = A.systemOf(p.id, s.installed[p.id])
    return { p, sys, agents: sys.agents.filter((a) => a.usedBy.some((u) => u.type === 'bot' && u.botId === bot.id)) }
  })
  return (
    <div className="flex h-full flex-col">
      <AgentsHeader project={key} crumbs={[]} />
      <Scroll wide>
        <h1 className="text-[28px] font-semibold tracking-tight">Cosa c'è nella cartella di {bot.name}</h1>
        <p className="mt-1 text-[14.5px] text-muted">
          <span className="font-mono text-[13px] text-fg">{root}/</span> · un bot non ha un sistema suo: ha la sua anima, le sue istruzioni e la sua memoria, e usa gli agenti dei progetti dove può agire.
        </p>

        <div className="mt-6">
          <RunningStrip botId={bot.id} showProject withQueue={false} />
        </div>

        <div className="mt-6 grid grid-cols-[repeat(auto-fill,minmax(330px,1fr))] gap-3">
          <MapCard icon={FileText} title="Istruzioni" count={1 + notes.length} sources={['SOUL.md', 'istruzioni/']}>
            <Row title="SOUL.md" sub="L'anima: chi è, cosa fa, le regole dalla chat" path={`${root}/SOUL.md`} tag={`${soulLines} righe`} onClick={() => go('SOUL.md')} />
            {notes.map((n) => (
              <Row key={n.id} title={n.path.replace('istruzioni/', '')} sub={n.title} path={`${root}/${n.path}`} tag="skill" onClick={() => go(n.path)} />
            ))}
          </MapCard>
          <MapCard icon={Sparkles} title="Memoria e configurazione" count={2} sources={['MEMORY.md', 'bot.json']}>
            <Row
              title="MEMORY.md"
              sub={`${bot.memory.filter((m) => m.status === 'ok').length} voci · ${bot.memoryMode === 'propose' ? 'propone, tu approvi' : 'scrive da sola'}`}
              path={`${root}/MEMORY.md`}
              onClick={() => go('MEMORY.md')}
            />
            <Row title="bot.json" sub={`piattaforma ${bot.platform} · ${bot.triggers.times.length ? 'con sveglia' : 'senza sveglia'} · ${bot.budget.used}/${bot.budget.runs} giri oggi`} path={`${root}/bot.json`} onClick={() => go('bot.json')} />
          </MapCard>
        </div>

        <Block title={`Cosa usa sui progetti abilitati · ${enabled.length}`}>
          {enabled.length === 0 ? (
            <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">Nessun progetto abilitato: guarda e basta. Le caselle sono in fondo alla barra.</p>
          ) : (
            <ul className="space-y-2">
              {uses.map(({ p, sys, agents }) => (
                <li key={p.id} className="rounded-2xl border border-line bg-panel px-4 py-3">
                  <div className="flex items-center gap-2">
                    <span className="text-[14.5px] font-medium">{p.name}</span>
                    <span className="text-[12.5px] text-muted">
                      {A.hasSystem(sys) ? `${sys.agents.length} agenti · ${sys.mcp.length} MCP · ${sys.pipelines.length} pipeline` : 'nessun sistema agentico'}
                    </span>
                    <span className="flex-1" />
                    <button type="button" onClick={() => s.go({ kind: 'agents', project: p.id })} className={pill}>
                      Mappa di {p.name} <ArrowRight className="size-3.5" aria-hidden />
                    </button>
                  </div>
                  {agents.length > 0 ? (
                    <div className="mt-1.5 flex flex-wrap gap-1.5">
                      {agents.map((a) => (
                        <button
                          key={a.id}
                          type="button"
                          onClick={() => s.go({ kind: 'agents', project: p.id, page: { type: 'agent', id: a.id } })}
                          className="inline-flex items-center gap-1.5 rounded-full border border-line px-2.5 py-0.5 font-mono text-[12px] transition-colors duration-150 hover:bg-hover"
                        >
                          <BotIcon className="size-3 text-muted" aria-hidden /> {a.name}
                        </button>
                      ))}
                    </div>
                  ) : (
                    <p className="mt-1 text-[12.5px] text-muted">Nessun agente di {p.name} lo cita: lì lavora con le sue istruzioni.</p>
                  )}
                </li>
              ))}
            </ul>
          )}
        </Block>
      </Scroll>
    </div>
  )
}

/* ---------- Barra 2 di un progetto: la scheda Agenti, breve ---------- */

export function ProjectAgentsTab({ id }: { id: string }) {
  const s = useStore()
  const sys = useSystem(id)
  const live = useLive({ project: id })
  const jobs = s.jobs.filter((j) => j.project === id)
  const openTerminal = useOpenTerminal()
  const v = s.view
  const onMap = v.kind === 'agents' && v.project === id && !v.page
  const is = (page: D.AgentsPage) => v.kind === 'agents' && v.project === id && JSON.stringify(v.page) === JSON.stringify(page)
  const termActive = (v.kind === 'terminal' && v.project === id) || (v.kind === 'chat' && v.tab === 'terminal' && s.chats.find((c) => c.id === v.chatId)?.project === id)
  const found = A.hasSystem(sys)
  return (
    <>
      <button
        type="button"
        aria-current={onMap ? 'page' : undefined}
        onClick={() => s.go({ kind: 'agents', project: id })}
        className={`mx-1 mb-2 flex w-[calc(100%-0.5rem)] items-center gap-2.5 rounded-xl border border-line px-3 py-2.5 text-left transition-colors duration-150 ${onMap ? 'bg-active' : 'bg-panel hover:bg-hover'}`}
      >
        <Workflow className="size-4 text-accent" aria-hidden />
        <span className="min-w-0 flex-1">
          <span className="block text-[14px] font-medium">Mappa del sistema</span>
          <span className="block truncate text-[12px] text-muted">
            {found ? `${sys.agents.length} agenti · ${sys.mcp.length} MCP · ${sys.pipelines.length} pipeline` : 'nessun sistema agentico trovato'}
          </span>
        </span>
        <ChevronRight className="size-3.5 text-muted" aria-hidden />
      </button>
      <ProjectQueue project={id} />
      <Group label={`In esecuzione ora · ${live.length}`}>
        {live.length === 0 && <li className="px-3 py-1.5 text-[13px] text-muted">Niente in corso.</li>}
        {live.map((it) => (
          <SideLive key={it.kind === 'run' ? it.run.id : it.job.id} item={it} />
        ))}
      </Group>
      {sys.agents.length > 0 && (
        <Group label="Agenti">
          {sys.agents.slice(0, 6).map((a) => (
            <Leaf
              key={a.id}
              label={a.name}
              active={is({ type: 'agent', id: a.id })}
              onClick={() => s.go({ kind: 'agents', project: id, page: { type: 'agent', id: a.id } })}
              trailing={<span className="shrink-0 text-[11.5px] text-muted">{a.plugin ? 'plugin' : A.PLAT_LABEL[a.plats[0]]}</span>}
            />
          ))}
          {sys.agents.length > 6 && <Leaf label={`Tutti e ${sys.agents.length}…`} muted active={false} onClick={() => s.go({ kind: 'agents', project: id })} />}
        </Group>
      )}
      {sys.pipelines.length > 0 && (
        <Group label="Pipeline">
          {sys.pipelines.map((p) => (
            <SidePipeline key={p.id} project={id} p={p} />
          ))}
        </Group>
      )}
      <Group label="Terminali e Lavori">
        <li>
          <button
            type="button"
            aria-current={termActive ? 'page' : undefined}
            onClick={() => openTerminal(id)}
            className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-1.5 text-left text-[14px] transition-colors duration-150 ${termActive ? 'bg-active font-medium' : 'hover:bg-hover'}`}
          >
            <SquareTerminal className="size-3.5 text-muted" aria-hidden />
            <span className="flex-1">zsh</span>
            <span className="text-[12px] font-normal text-muted">{s.terminalMode === 'tab' ? 'nella chat' : 'pronto'}</span>
          </button>
        </li>
        {jobs.length === 0 && <li className="px-3 py-1.5 text-[13px] text-muted">Ancora nessun lavoro.</li>}
        <JobList id={id} />
      </Group>
      <Group label="Altro">
        <Leaf label="Marketplace" active={is({ type: 'market' })} onClick={() => s.go({ kind: 'agents', project: id, page: { type: 'market' } })} trailing={<Store className="size-3.5 text-muted" aria-hidden />} />
      </Group>
    </>
  )
}

function SideLive({ item }: { item: LiveItem }) {
  const s = useStore()
  const now = useNow()
  const starter = useStarter()
  const openTerminal = useOpenTerminal()
  const title = item.kind === 'run' ? item.run.title : item.job.title
  const who = item.kind === 'run' ? starter(item.run.by, item.run.project).label : (item.job.by ?? 'Lavoro')
  const time = item.kind === 'run' ? A.elapsed(now - item.run.startedAt) : 'Lavoro'
  const open = () => {
    if (item.kind === 'job') return s.go({ kind: 'job', jobId: item.job.id })
    const r = item.run
    if (r.target.type === 'session' && r.by.type === 'terminal') return openTerminal(r.project)
    s.go(runTarget(r))
  }
  return (
    <li>
      <button type="button" onClick={open} className="flex w-full items-start gap-2.5 rounded-lg px-3 py-2 text-left transition-colors duration-150 hover:bg-hover">
        <span className="mt-1.5">
          <RunningDot label="in esecuzione" />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[14px]">{title}</span>
          <span className="block truncate text-[12px] text-muted">
            {who} · {time}
          </span>
        </span>
      </button>
    </li>
  )
}

function SidePipeline({ project, p }: { project: string; p: A.Pipeline }) {
  const s = useStore()
  const { running, past } = usePipelineState(project, p)
  const v = s.view
  const active = v.kind === 'agents' && v.project === project && v.page?.type === 'pipeline' && v.page.id === p.id
  const last = past[0]
  return (
    <Leaf
      label={p.name}
      active={active}
      onClick={() => s.go({ kind: 'agents', project, page: { type: 'pipeline', id: p.id, run: running?.id } })}
      trailing={
        running ? (
          <RunningDot label="in esecuzione" />
        ) : last ? (
          <span className={`size-1.5 rounded-full ${last.status === 'failed' ? 'bg-[var(--del-fg)]' : last.status === 'success' ? 'bg-[var(--run)]' : 'bg-[var(--line)]'}`} title={STATUS_LABEL[last.status]}>
            <span className="sr-only">{STATUS_LABEL[last.status]}</span>
          </span>
        ) : null
      }
    />
  )
}

/** Quante cose sono in corso in tutto: per il pallino della barra 1. */
export function useLiveCount() {
  return useLive().length
}
