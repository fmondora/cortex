// Scheda Agenti nel riquadro (T6, piano §5.4): la mappa del sistema agentico scoperto davvero nella
// cartella (progetto o bot), il dettaglio di un agente e l'esploratore Marketplace. In cima,
// «In esecuzione ora» di quel luogo. Niente dati finti: tutto arriva da Rust.

import { Children, useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  AlertTriangle,
  Bot as BotIcon,
  ChevronRight,
  Download,
  FileText,
  GitBranch,
  MessageSquare,
  Package,
  Plug,
  RefreshCw,
  Search,
  Sparkles,
  SquareSlash,
  Store,
  Trash2,
  WandSparkles,
  Webhook,
  Workflow,
  X,
} from 'lucide-react'
import type { AgentDef, AgentDetail, AgenticMap, McpServer, Platform, PluginInfo, Project, RecentRun, RunningItem, UsedBy } from '../ipc/types'
import { detailKey, useAgentic, type AgenticPage } from '../state/agentic'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { useChats } from '../state/chats'
import { useBotList } from '../state/bots'
import { ConfirmButton } from '../shell/ConfirmButton'
import { RunningList } from '../attention/RunningList'
import { starterLabel } from '../attention/model'
import { botIdOf, isBotPlace } from '../bots/model'
import { PipelinePage } from '../pipelines/PipelinePane'
import { ReadWithAI } from '../pipelines/ReadWithAI'
import { marketOf, originTag } from './origin'

export const pill = 'inline-flex items-center gap-1.5 rounded-full border border-line px-3 py-1 text-[12.5px] transition-colors duration-150 hover:bg-hover disabled:opacity-40'
const pillSolid = 'inline-flex items-center gap-1.5 rounded-full bg-fg px-3 py-1 text-[12.5px] text-bg transition-opacity duration-150 hover:opacity-85 disabled:opacity-40'
const mono = 'font-mono text-[11.5px] text-muted'

export const PLATFORM_LABEL: Record<Platform, string> = { claude: 'Claude', codex: 'Codex', qwen: 'Qwen', gemini: 'Gemini', cursor: 'Cursor' }

function Plats({ list }: { list: Platform[] }) {
  return (
    <span className="flex shrink-0 flex-wrap gap-1">
      {list.map((p) => (
        <span key={p} className="rounded-full border border-line px-1.5 py-px text-[10.5px] font-medium text-muted" data-platform={p}>
          {PLATFORM_LABEL[p]}
        </span>
      ))}
    </span>
  )
}

export function Scroll({ children }: { children: ReactNode }) {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-[1120px] px-8 pt-6 pb-24">{children}</div>
    </div>
  )
}

export function Header({ place, name, crumbs, onMarket }: { place: string; name: string; crumbs: string[]; onMarket?: () => void }) {
  const go = useAgentic((s) => s.go)
  const loading = useAgentic((s) => s.loading[place] ?? false)
  const all = [name, 'Agenti', ...crumbs]
  return (
    <div className="flex items-center gap-3 border-b border-line px-6 py-2.5 text-[13px] text-muted">
      <nav aria-label="Percorso" className="flex min-w-0 flex-1 items-center gap-1">
        {all.map((c, i) => (
          <span key={i} className="flex min-w-0 items-center gap-1">
            {i > 0 && <ChevronRight className="size-3.5 shrink-0" aria-hidden />}
            {i === 1 && crumbs.length > 0 ? (
              <button type="button" onClick={() => go(place, { type: 'map' })} className="truncate hover:text-fg hover:underline">
                {c}
              </button>
            ) : (
              <span className={`truncate ${i === all.length - 1 ? 'text-fg' : ''}`}>{c}</span>
            )}
          </span>
        ))}
      </nav>
      <button type="button" onClick={() => void useAgentic.getState().load(place)} className={pill} aria-label="Rileggi la cartella">
        <RefreshCw className={`size-3.5 ${loading ? 'animate-spin' : ''}`} aria-hidden /> Rileggi
      </button>
      {onMarket && (
        <button type="button" onClick={onMarket} className={pill}>
          <Store className="size-3.5" aria-hidden /> Marketplace
        </button>
      )}
    </div>
  )
}

/* ---------- Mappa ---------- */

function MapCard({ id, icon: Icon, title, count, sources, plats, action, children }: { id: string; icon: typeof BotIcon; title: string; count: number; sources: string[]; plats?: Platform[]; action?: ReactNode; children: ReactNode }) {
  const [all, setAll] = useState(false)
  const list = Children.toArray(children)
  const shown = all ? list : list.slice(0, 6)
  return (
    <section data-testid={`card-${id}`} data-count={count} aria-label={`${title}: ${count}`} className="item-enter flex flex-col rounded-3xl border border-line bg-panel p-4">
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
      {(list.length > 6 || action) && (
        <div className="mt-1 flex items-center justify-between gap-2 border-t border-line pt-2">
          {list.length > 6 ? (
            <button type="button" onClick={() => setAll((x) => !x)} className={pill}>
              {all ? 'Meno' : `Altri ${list.length - 6}`}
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
  origin,
  warn,
  onClick,
}: {
  title: string
  sub?: string
  path?: string
  plats?: Platform[]
  tag?: string
  /** Origine e luogo (T9), come badge a parte. */
  origin?: string
  warn?: string
  onClick?: () => void
}) {
  const body = (
    <>
      <span className="flex items-center gap-2">
        <span className="min-w-0 truncate text-[14px] font-medium">{title}</span>
        {warn && (
          <span title={warn} className="inline-flex shrink-0 items-center gap-1 rounded-full bg-[var(--del-bg)] px-1.5 py-px text-[11px] text-[var(--del-fg)]">
            <AlertTriangle className="size-3" aria-hidden /> avviso
          </span>
        )}
        <span className="flex-1" />
        {plats && plats.length > 0 && <Plats list={plats} />}
        {origin && (
          <span data-testid="origin-badge" className="shrink-0 rounded-full bg-hover px-1.5 py-px text-[11px] text-muted">
            {origin}
          </span>
        )}
        {tag && <span className="shrink-0 rounded-full bg-hover px-1.5 py-px text-[11px] text-muted">{tag}</span>}
      </span>
      {sub && <span className="block truncate text-[12.5px] text-muted">{sub}</span>}
      {path && <span className={`block truncate ${mono} opacity-80`}>{path}</span>}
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

function McpRow({ place, m }: { place: string; m: McpServer }) {
  const [open, setOpen] = useState(false)
  const probe = useAgentic((s) => s.probes[detailKey(place, m.id)])
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const result = probe && probe !== 'running' && !('error' in probe) ? probe : null
  const state = probe === 'running' ? 'in prova…' : result ? (result.ok ? 'connesso' : 'errore') : probe && 'error' in probe ? 'non provato' : 'non provato'
  return (
    <li data-testid="mcp-row">
      <button type="button" aria-expanded={open} onClick={() => setOpen((o) => !o)} className="block w-full rounded-xl px-3 py-2 text-left transition-colors duration-150 hover:bg-hover">
        <span className="flex items-center gap-2">
          <span className={`size-2 shrink-0 rounded-full ${result?.ok ? 'bg-[var(--run)]' : result ? 'bg-[var(--del-fg)]' : 'border border-muted'}`} aria-hidden />
          <span className="min-w-0 truncate text-[14px] font-medium">{m.name}</span>
          <span className="text-[12px] text-muted" data-testid="mcp-state">
            {state}
          </span>
          <span className="flex-1" />
          <span className="text-[11.5px] text-muted">{m.transport}</span>
          <Plats list={m.platforms} />
        </span>
        <span className={`block truncate ${mono} opacity-80`}>{m.plugin ? `plugin ${m.plugin}` : m.path}</span>
      </button>
      {open && (
        <div className="fade-in space-y-1.5 px-3 pb-2">
          <p className={`${mono} break-all`}>{m.transport === 'stdio' ? `$ ${m.command}` : m.command}</p>
          {m.envKeys.length > 0 && <p className="text-[12px] text-muted">Variabili: {m.envKeys.join(', ')} (valori non mostrati)</p>}
          {result && (
            <p className={`text-[12.5px] ${result.ok ? '' : 'text-[var(--del-fg)]'}`}>
              {result.message}
              {result.tools.length > 0 && <span className="text-muted"> · {result.tools.join(', ')}</span>}
            </p>
          )}
          {probe && probe !== 'running' && 'error' in probe && <p className="text-[12.5px] text-[var(--del-fg)]">{probe.error}</p>}
          {m.transport === 'stdio' ? (
            <ConfirmButton
              label={
                <>
                  <Plug className="size-3.5" aria-hidden /> Prova la connessione
                </>
              }
              question={`Avvio «${m.command.split(' ')[0]}» nella cartella del progetto per provarlo?`}
              confirmLabel="Avvia e prova"
              disabled={probe === 'running' || !writable}
              onConfirm={() => void useAgentic.getState().probe(place, m.id)}
              className={pill}
            />
          ) : (
            <p className="text-[12px] text-muted">Server remoto: niente prova (Cortex non usa la rete).</p>
          )}
        </div>
      )}
    </li>
  )
}

function useLiveFilter(place: string, bot: boolean) {
  const botId = bot ? (botIdOf(place) ?? '') : ''
  return useMemo(() => (r: RunningItem) => (bot ? (r.botId ?? '').toUpperCase() === botId.toUpperCase() : (r.projectId ?? '').toUpperCase() === place.toUpperCase()), [place, bot, botId])
}

function EnabledProjects({ botId }: { botId: string }) {
  const bots = useBotList()
  const projects = useApp((s) => s.boot?.projects.projects ?? [])
  const bot = bots.find((b) => b.config.id.toUpperCase() === botId.toUpperCase())
  const enabled = projects.filter((p) => bot?.config.enabledProjects.some((e) => e.toUpperCase() === p.id.toUpperCase()))
  return (
    <section className="mt-8">
      <h2 className="mb-2 text-[13px] font-semibold tracking-tight">Cosa usa sui progetti abilitati · {enabled.length}</h2>
      {enabled.length === 0 ? (
        <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">Nessun progetto abilitato: guarda e basta.</p>
      ) : (
        <ul className="space-y-1.5">
          {enabled.map((p) => (
            <li key={p.id}>
              <button
                type="button"
                onClick={() => {
                  useApp.getState().select({ kind: 'project', id: p.id })
                  useWork.getState().setPane(p.id, 'agents')
                  useAgentic.getState().go(p.id, { type: 'map' })
                }}
                className="flex w-full items-center gap-2 rounded-2xl border border-line bg-panel px-4 py-2.5 text-left text-[14px] hover:bg-hover"
              >
                <span className="flex-1">{p.name}</span>
                <span className="text-[12.5px] text-muted">Mappa di {p.name}</span>
                <ChevronRight className="size-3.5 text-muted" aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

function SystemMap({ place, name, map }: { place: string; name: string; map: AgenticMap }) {
  const go = useAgentic((s) => s.go)
  const filter = useLiveFilter(place, map.bot)
  const [showWarnings, setShowWarnings] = useState(false)
  const toAgent = (a: AgentDef) => go(place, { type: 'agent', path: a.path })
  const empty = map.instructions.length + map.agents.length + map.commands.length + map.skills.length + map.hooks.length + map.mcp.length + map.plugins.length + map.pipelines.length === 0 && !map.marketplaceFile
  const warnOf = (path: string) =>
    map.warnings
      .filter((w) => w.path === path)
      .map((w) => w.message)
      .join(' ') || undefined
  const missing = [
    !map.instructions.length && 'Istruzioni',
    !map.agents.length && 'Agenti',
    !map.commands.length && 'Comandi',
    !map.skills.length && 'Skill',
    !map.hooks.length && 'Hook',
    !map.mcp.length && 'Server MCP',
  ].filter(Boolean) as string[]
  const uniq = <T,>(xs: T[]) => [...new Set(xs)]

  return (
    <div data-testid="agentic-map" className="flex h-full flex-col">
      <Header place={place} name={name} crumbs={[]} onMarket={map.bot ? undefined : () => go(place, { type: 'market' })} />
      <Scroll>
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div className="min-w-0">
            <h1 className="text-[26px] font-semibold tracking-tight">{map.bot ? `Cosa c'è nella cartella di ${name}` : `Il sistema agentico di ${name}`}</h1>
            <p className="mt-1 text-[14px] text-muted">
              Trovato in <span className="font-mono text-[12.5px] break-all text-fg">{map.root}/</span>
              {!empty && ' · con il file da cui viene ogni cosa.'}
            </p>
          </div>
          <div className="flex items-center gap-2">
            {map.platforms.length > 0 && <Plats list={map.platforms} />}
            <span className="text-[12px] text-muted tabular-nums" title="Tempo della scansione">
              {map.elapsedMs.toFixed(0)} ms
            </span>
          </div>
        </div>

        <section aria-label="In esecuzione ora" data-testid="running-strip" className="mt-6 rounded-2xl border border-line bg-panel/60 px-4 py-3">
          <h2 className="mb-2 text-[11px] font-semibold tracking-[0.1em] text-muted uppercase">In esecuzione ora</h2>
          <RunningList filter={filter} emptyText="Niente in esecuzione qui, adesso." />
        </section>

        {map.truncated && <p className="mt-4 text-[13px] text-muted">Cartella molto grande: la scansione si è fermata ai limiti, qualcosa può mancare.</p>}

        {empty ? (
          <div className="view-enter mx-auto mt-14 max-w-[480px] pb-10 text-center" data-testid="agentic-empty">
            <span className="mx-auto grid size-14 place-items-center rounded-full bg-hover">
              <Sparkles className="size-6 text-muted" aria-hidden />
            </span>
            <p className="mt-5 text-[20px] font-medium tracking-tight">Nessun sistema agentico trovato</p>
            <p className="mt-2 text-[15px] leading-7 text-muted">
              Qui non ci sono istruzioni, agenti né server MCP. Aggiungi un <span className="font-mono text-[13.5px] text-fg">CLAUDE.md</span> o un agente in <span className="font-mono text-[13.5px] text-fg">.claude/agents/</span>, e comparirà in questa mappa.
            </p>
            {!map.bot && (
              <button type="button" onClick={() => go(place, { type: 'market' })} className={`${pill} mt-5`}>
                <Store className="size-3.5" aria-hidden /> Oppure guarda il Marketplace
              </button>
            )}
          </div>
        ) : (
          <>
            <div className="mt-6 grid grid-cols-[repeat(auto-fill,minmax(330px,1fr))] gap-3">
              {map.instructions.length > 0 && (
                <MapCard id="instructions" icon={FileText} title="Istruzioni" count={map.instructions.length} sources={map.bot ? ['SOUL.md', 'istruzioni/', 'CLAUDE.md'] : ['CLAUDE.md', 'AGENTS.md', '.cursor/rules/']} plats={uniq(map.instructions.flatMap((i) => i.platforms))}>
                  {map.instructions.map((i) => (
                    <Row key={i.path} title={i.name} sub={i.summary} path={i.path} plats={i.platforms} tag={i.nested ? 'annidato' : `${i.lines} righe`} />
                  ))}
                </MapCard>
              )}
              {map.agents.length > 0 && (
                <MapCard id="agents" icon={BotIcon} title="Agenti" count={map.agents.length} sources={['.claude/agents/', '.qwen/agents/', 'plugin']} plats={uniq(map.agents.flatMap((a) => a.platforms))}>
                  {map.agents.map((a) => (
                    <Row
                      key={a.path}
                      title={a.name}
                      sub={a.description}
                      path={a.plugin ? `plugin ${a.plugin}` : a.path}
                      plats={a.platforms}
                      origin={a.origin === 'repo' && a.location === 'local' ? undefined : originTag(a.origin, a.location, marketOf(a.plugin))}
                      tag={a.toVerify ? 'da verificare' : (a.model ?? undefined)}
                      warn={a.warnings.join(' ') || undefined}
                      onClick={() => toAgent(a)}
                    />
                  ))}
                </MapCard>
              )}
              {map.commands.length > 0 && (
                <MapCard id="commands" icon={SquareSlash} title="Comandi" count={map.commands.length} sources={['.claude/commands/', 'plugin']} plats={uniq(map.commands.flatMap((c) => c.platforms))}>
                  {map.commands.map((c) => (
                    <Row key={c.path} title={`/${c.name}`} sub={c.description} path={c.plugin ? `plugin ${c.plugin}` : c.path} warn={warnOf(c.path)} />
                  ))}
                </MapCard>
              )}
              {map.skills.length > 0 && (
                <MapCard id="skills" icon={Sparkles} title="Skill" count={map.skills.length} sources={['.claude/skills/', 'skill dei plugin']} plats={['claude']}>
                  {map.skills.map((x) => (
                    <Row key={x.path} title={x.name} sub={x.description} path={x.plugin ? `plugin ${x.plugin}` : x.path} />
                  ))}
                </MapCard>
              )}
              {map.hooks.length > 0 && (
                <MapCard id="hooks" icon={Webhook} title="Hook" count={map.hooks.length} sources={['.claude/settings.json', '.claude/settings.local.json']} plats={['claude']}>
                  {map.hooks.map((h) => (
                    <li key={h.id} className="rounded-xl px-3 py-2">
                      <span className="flex items-center gap-2 text-[13.5px]">
                        <span className="font-medium">{h.event}</span>
                        {h.matcher && <span className="rounded-md bg-hover px-1.5 font-mono text-[11.5px]">{h.matcher}</span>}
                        <span className="flex-1" />
                        <span className={mono}>{h.plugin ? `plugin ${h.plugin}` : h.path}</span>
                      </span>
                      <span className={`mt-0.5 block truncate ${mono} text-fg/80`}>$ {h.command}</span>
                    </li>
                  ))}
                </MapCard>
              )}
              {map.mcp.length > 0 && (
                <MapCard id="mcp" icon={Plug} title="Server MCP" count={map.mcp.length} sources={['.mcp.json', '.cursor/mcp.json', 'plugin']} plats={uniq(map.mcp.flatMap((m) => m.platforms))}>
                  {map.mcp.map((m) => (
                    <McpRow key={m.id} place={place} m={m} />
                  ))}
                </MapCard>
              )}
              {!map.bot && (
                <MapCard
                  id="plugins"
                  icon={Package}
                  title="Plugin e Marketplace"
                  count={map.plugins.length}
                  sources={[map.marketplaceFile ?? 'nessun marketplace nel repo', 'enabledPlugins in .claude/settings.json']}
                  action={
                    <button type="button" onClick={() => go(place, { type: 'market' })} className={pill}>
                      <Store className="size-3.5" aria-hidden /> Apri il Marketplace
                    </button>
                  }
                >
                  {map.plugins.length === 0 && <li className="px-3 py-2 text-[13px] text-muted">Nessun plugin installato nel progetto.</li>}
                  {map.plugins.map((p) => (
                    <Row
                      key={p.id}
                      title={p.name}
                      sub={p.description || (p.location === 'missing' ? 'File non trovati su questo Mac (né nel repo né nella cache dei plugin di Claude Code).' : undefined)}
                      path={`${p.dir ?? `marketplace ${p.marketplace}`}${p.version ? ` · v${p.version}` : ''}`}
                      origin={originTag(p.origin, p.location, p.marketplace)}
                      onClick={() => go(place, { type: 'market', market: p.marketplace, plugin: p.id })}
                    />
                  ))}
                </MapCard>
              )}
              {!map.bot && (
                <MapCard
                  id="pipelines"
                  icon={Workflow}
                  title="Pipeline · cooperazione agentica"
                  count={map.pipelines.length}
                  sources={['.cortex/pipelines/']}
                  action={
                    <button type="button" onClick={() => go(place, { type: 'read' })} className={pill}>
                      <WandSparkles className="size-3.5" aria-hidden /> Leggi con l'AI
                    </button>
                  }
                >
                  {map.pipelines.length === 0 && <li className="px-3 py-2 text-[13px] text-muted">Nessuna pipeline. «Leggi con l'AI» ne propone una dagli agenti che ci sono.</li>}
                  {map.pipelines.map((p) => (
                    <Row key={p.id} title={p.name} sub={`${p.steps} passi · ${p.gates} cancelli`} path={p.path} onClick={() => go(place, { type: 'pipeline', id: p.id })} />
                  ))}
                </MapCard>
              )}
            </div>
            {missing.length > 0 && <p className="mt-4 px-1 text-[13px] text-muted">Non trovati qui: {missing.join(', ')}.</p>}
          </>
        )}

        {map.warnings.length > 0 && (
          <section className="mt-6">
            <button type="button" aria-expanded={showWarnings} onClick={() => setShowWarnings((x) => !x)} className={pill}>
              <AlertTriangle className="size-3.5" aria-hidden /> Avvisi · {map.warnings.length}
            </button>
            {showWarnings && (
              <ul className="fade-in mt-2 space-y-1 text-[13px]">
                {map.warnings.map((w, i) => (
                  <li key={i} className="flex gap-2">
                    <span className={`${mono} shrink-0`}>{w.path}</span>
                    <span>{w.message}</span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        )}

        {map.bot && <EnabledProjects botId={botIdOf(place) ?? ''} />}
      </Scroll>
    </div>
  )
}

/* ---------- Dettaglio agente ---------- */

export function Block({ title, hint, action, children }: { title: string; hint?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="mt-8">
      <div className="mb-2 flex flex-wrap items-end justify-between gap-2">
        <div>
          <h2 className="text-[15px] font-semibold tracking-tight">{title}</h2>
          {hint && <p className="text-[12.5px] text-muted">{hint}</p>}
        </div>
        {action}
      </div>
      {children}
    </section>
  )
}

const KIND_LABEL: Record<UsedBy['kind'], string> = { chat: 'chat', bot: 'bot', session: 'sessione', pipeline: 'pipeline', agent: 'agente' }

function openUsedBy(place: string, u: UsedBy) {
  const projectPlace = !isBotPlace(place)
  switch (u.kind) {
    case 'chat':
      useWork.getState().setPane(place, 'chat')
      void useChats.getState().openChat(place, u.id)
      return
    case 'bot':
      useApp.getState().select({ kind: 'bot', id: u.id })
      return
    case 'session':
      if (projectPlace) useWork.getState().openSession(place, u.id)
      return
    case 'agent':
      useAgentic.getState().go(place, { type: 'agent', path: u.id })
      return
  }
}

const STATUS_LABEL: Record<RecentRun['status'], string> = { running: 'in esecuzione', done: 'riuscito', failed: 'fallito', stopped: 'fermato', ended: 'finito' }

function when(iso: string | null) {
  if (!iso) return ''
  const d = new Date(iso)
  return d.toLocaleString('it-IT', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })
}

function ConfigBlock({ place, d }: { place: string; d: AgentDetail }) {
  const key = detailKey(place, d.agent.path)
  const draft = useAgentic((s) => s.drafts[key])
  const base = useAgentic((s) => s.base[key])
  const conflict = useAgentic((s) => s.conflicts[key] ?? false)
  const saving = useAgentic((s) => s.saving[key] ?? false)
  const notice = useAgentic((s) => s.notices[key] ?? null)
  const { setDraft, saveAgent, reloadAgent } = useAgentic.getState()
  const raw = draft ?? d.raw
  const edited = draft !== undefined && draft !== d.raw
  const changedOnDisk = draft !== undefined && base !== undefined && base !== d.hash
  const banner = conflict || changedOnDisk
  return (
    <Block title="Configurazione" hint={d.editable ? 'Il frontmatter letto dal file; il file grezzo a destra si può modificare.' : 'In sola lettura (plugin, file grande o cartella protetta).'}>
      {banner && (
        <div role="alert" data-testid="agent-conflict" className="mb-3 flex flex-wrap items-center gap-3 rounded-2xl border border-[var(--del-fg)]/40 bg-[var(--del-bg)] px-4 py-2.5 text-[13.5px]">
          <AlertTriangle className="size-4 shrink-0 text-[var(--del-fg)]" aria-hidden />
          <span className="min-w-0 flex-1">Il file è cambiato su disco mentre lo modificavi: non ho sovrascritto niente.</span>
          <button type="button" onClick={() => void reloadAgent(place, d.agent.path)} className={pill}>
            Ricarica dal disco
          </button>
          <ConfirmButton label="Mantieni la mia" question="Sovrascrivo il file su disco con la tua versione?" confirmLabel="Sovrascrivi" danger onConfirm={() => void saveAgent(place, d.agent.path, true)} className={pill} />
        </div>
      )}
      <div className="grid gap-3 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
        <dl className="rounded-2xl border border-line bg-panel px-4 py-2">
          {d.fields.length === 0 && <p className="py-2 text-[13px] text-muted">Nessun frontmatter.</p>}
          {d.fields.map((f, i) => (
            <div key={f.key} className={`grid grid-cols-[110px_minmax(0,1fr)] gap-3 py-2 text-[13.5px] ${i < d.fields.length - 1 ? 'border-b border-line' : ''}`}>
              <dt className="text-muted">{f.key}</dt>
              <dd className="break-words">{f.value}</dd>
            </div>
          ))}
          {d.agent.warnings.length > 0 && (
            <div className="border-t border-line py-2 text-[12.5px] text-[var(--del-fg)]">
              {d.agent.warnings.map((w) => (
                <p key={w}>{w}</p>
              ))}
            </div>
          )}
        </dl>
        <div className="flex flex-col rounded-2xl border border-line bg-panel">
          <div className="flex items-center gap-2 border-b border-line px-4 py-2">
            <span className={`${mono} min-w-0 flex-1 truncate`}>{d.agent.path}</span>
            {notice && <span className="text-[12px] text-muted">{notice}</span>}
            {edited && !banner && (
              <>
                <button type="button" onClick={() => setDraft(place, d.agent.path, null)} className={pill}>
                  Annulla
                </button>
                <ConfirmButton label="Salva" question={`Salvo ${d.agent.path.split('/').pop()}?`} confirmLabel="Salva" disabled={saving} onConfirm={() => void saveAgent(place, d.agent.path)} className={pillSolid} />
              </>
            )}
          </div>
          <textarea
            value={raw}
            readOnly={!d.editable}
            onChange={(e) => setDraft(place, d.agent.path, e.target.value)}
            spellCheck={false}
            aria-label={`File grezzo di ${d.agent.name}`}
            className="min-h-[260px] flex-1 resize-y bg-transparent px-4 py-3 font-mono text-[12.5px] leading-6 focus:outline-none"
          />
        </div>
      </div>
    </Block>
  )
}

function highlight(text: string, needle: string) {
  if (!needle) return text
  const i = text.toLowerCase().indexOf(needle)
  if (i < 0) return text
  return (
    <>
      {text.slice(0, i)}
      <mark className="rounded bg-[color-mix(in_oklab,var(--accent)_25%,transparent)] text-fg">{text.slice(i, i + needle.length)}</mark>
      {text.slice(i + needle.length)}
    </>
  )
}

function AgentDetailView({ place, name, path }: { place: string; name: string; path: string }) {
  const key = detailKey(place, path)
  const d = useAgentic((s) => s.details[key])
  const error = useAgentic((s) => s.detailErrors[key] ?? null)
  const bots = useBotList()
  const [q, setQ] = useState('')
  const go = useAgentic((s) => s.go)
  useEffect(() => {
    if (!d) void useAgentic.getState().loadDetail(place, path)
  }, [d, place, path])
  if (!d) {
    return (
      <div className="flex h-full flex-col">
        <Header place={place} name={name} crumbs={[path.split('/').pop() ?? path]} />
        <Scroll>{error ? <p className="mt-10 text-center text-muted">{error}</p> : <p className="mt-10 text-center text-muted">Leggo l’agente…</p>}</Scroll>
      </div>
    )
  }
  const a = d.agent
  const needle = q.trim().toLowerCase()
  const memories = d.memories.filter((m) => !needle || m.text.toLowerCase().includes(needle))
  const names = bots.map((b) => ({ id: b.config.id, name: b.config.name }))
  return (
    <div data-testid="agent-detail" className="flex h-full flex-col">
      <Header place={place} name={name} crumbs={[a.name]} onMarket={isBotPlace(place) ? undefined : () => go(place, { type: 'market' })} />
      <Scroll>
        <div className="flex flex-wrap items-start gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-hover">
            <BotIcon className="size-5 text-accent" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h1 className="flex flex-wrap items-center gap-2 text-[24px] font-semibold tracking-tight">
              {a.name}
              <Plats list={a.platforms} />
              {a.toVerify && <span className="rounded-full bg-hover px-2 py-px text-[11.5px] text-muted">formato da verificare</span>}
            </h1>
            <p className="mt-1 text-[15px] leading-7 text-muted">{a.description}</p>
          </div>
        </div>

        <ConfigBlock place={place} d={d} />

        <div className="grid gap-x-6 lg:grid-cols-2">
          <Block title="Provenienza">
            <div className="rounded-2xl border border-line bg-panel px-4 py-3.5">
              {d.provenance.kind === 'plugin' ? (
                <>
                  <p className="text-[14.5px]">
                    Dal plugin <span className="font-medium">{d.provenance.plugin}</span>
                    {d.provenance.marketplace && (
                      <>
                        {' '}
                        del marketplace <span className="font-medium">{d.provenance.marketplace}</span>
                      </>
                    )}
                  </p>
                  <p className="mt-1 flex flex-wrap gap-1.5 text-[12px]" data-testid="provenance-tags">
                    <span className="rounded-full bg-hover px-2 py-px text-muted" data-origin={d.provenance.origin}>
                      Origine: {d.provenance.origin === 'repo' ? 'repo' : `marketplace ${d.provenance.marketplace ?? ''}`.trim()}
                    </span>
                    <span className="rounded-full bg-hover px-2 py-px text-muted" data-location={d.provenance.location}>
                      Luogo: {d.provenance.location === 'local' ? 'questo Mac' : d.provenance.location === 'remote' ? 'remoto' : 'non su questo Mac'}
                    </span>
                  </p>
                  <p className={`${mono} mt-0.5`}>{d.provenance.path}</p>
                  <button type="button" onClick={() => go(place, { type: 'market', market: d.provenance.marketplace ?? undefined, plugin: a.plugin ?? undefined })} className={`${pill} mt-2`}>
                    <Store className="size-3.5" aria-hidden /> Vedi nel Marketplace
                  </button>
                </>
              ) : (
                <>
                  <p className="text-[14.5px]">File nel repo</p>
                  <p className={`${mono} mt-0.5`}>{d.provenance.path}</p>
                  <p className="mt-1 text-[12.5px] text-muted">Si modifica qui, si versiona con il codice.</p>
                </>
              )}
            </div>
          </Block>
          <Block title={`Usato da · ${d.usedBy.length}`} hint="Chat, bot, Sessioni e pipeline che lo citano per nome.">
            <ul className="rounded-2xl border border-line bg-panel p-1.5" data-testid="used-by">
              {d.usedBy.length === 0 && <li className="px-3 py-2 text-[13.5px] text-muted">Nessuno lo cita, per ora.</li>}
              {d.usedBy.map((u) => {
                const Icon = u.kind === 'chat' ? MessageSquare : u.kind === 'session' ? GitBranch : u.kind === 'pipeline' ? Workflow : BotIcon
                const can = u.kind !== 'pipeline' && !(u.kind === 'session' && isBotPlace(place))
                return (
                  <li key={`${u.kind}:${u.id}`} data-kind={u.kind}>
                    <button type="button" disabled={!can} onClick={() => openUsedBy(place, u)} className="flex w-full items-center gap-3 rounded-xl px-2.5 py-1.5 text-left transition-colors duration-150 hover:bg-hover disabled:pointer-events-none">
                      <Icon className="size-4 shrink-0 text-muted" aria-hidden />
                      <span className="min-w-0 flex-1 truncate text-[14px]">{u.title}</span>
                      {u.where && <span className={mono}>{u.where}</span>}
                      <span className="text-[12px] text-muted">{KIND_LABEL[u.kind]}</span>
                      {can && <ChevronRight className="size-3.5 text-muted" aria-hidden />}
                    </button>
                  </li>
                )
              })}
            </ul>
          </Block>
        </div>

        <Block
          title={`Memorie · ${d.memories.length}`}
          hint={d.memories.length ? `In ${[...new Set(d.memories.map((m) => m.path))].join(', ')}` : undefined}
          action={
            d.memories.length > 0 && (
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
          {d.memories.length === 0 ? (
            <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">{d.memoryNote ?? 'Nessuna memoria.'}</p>
          ) : (
            <ul className="space-y-1.5" data-testid="memories">
              {memories.length === 0 && <li className="px-1 text-[13.5px] text-muted">Nessuna memoria contiene «{q}».</li>}
              {memories.map((m) => (
                <li key={`${m.path}:${m.line}`} className="flex items-baseline gap-3 rounded-2xl border border-line bg-panel px-4 py-2.5">
                  <span className={`${mono} w-14 shrink-0`}>r. {m.line}</span>
                  <span className="min-w-0 flex-1 text-[14px] leading-6">{highlight(m.text, needle)}</span>
                </li>
              ))}
            </ul>
          )}
        </Block>

        <Block title="Giri recenti" hint="Dal registro «in esecuzione» di questa sessione, dalle Sessioni e dal registro dei bot che lo citano.">
          {d.runs.length === 0 ? (
            <p className="text-[13.5px] text-muted">Ancora nessun giro.</p>
          ) : (
            <ul className="divide-y divide-line rounded-2xl border border-line bg-panel" data-testid="runs">
              {d.runs.map((r) => (
                <li key={r.id} className="flex items-center gap-3 px-4 py-2.5 text-[13.5px]">
                  <span className={`shrink-0 rounded-full px-2 py-px text-[11.5px] font-medium ${r.status === 'failed' ? 'bg-[var(--del-bg)] text-[var(--del-fg)]' : r.status === 'running' ? 'bg-[color-mix(in_oklab,var(--run)_18%,transparent)]' : 'bg-hover text-muted'}`}>{STATUS_LABEL[r.status]}</span>
                  <span className="min-w-0 flex-1 truncate">{r.title}</span>
                  <span className="text-[12px] text-muted">{KIND_LABEL[r.kind]}</span>
                  {r.startedBy && <span className="hidden text-[12px] text-muted md:inline">{starterLabel(r.startedBy, { bots: names })}</span>}
                  <span className="w-28 shrink-0 text-right text-[12.5px] text-muted">{when(r.startedAt)}</span>
                </li>
              ))}
            </ul>
          )}
        </Block>
      </Scroll>
    </div>
  )
}

/* ---------- Marketplace ---------- */

type MarketFilter = 'all' | 'installed' | 'available'

function PluginCard({ place, p, focused }: { place: string; p: PluginInfo; focused: boolean }) {
  const [open, setOpen] = useState(focused)
  const busy = useAgentic((s) => s.busyPlugin[p.id] ?? null)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const act = (a: 'install' | 'remove') => void useAgentic.getState().pluginAction(place, p.id, a)
  const c = p.contents
  return (
    <li data-testid="plugin-card" data-plugin={p.id} className={`rounded-2xl border bg-panel ${focused ? 'border-accent' : 'border-line'}`}>
      <div className="flex items-start gap-3 px-4 py-3.5">
        <button type="button" aria-expanded={open} onClick={() => setOpen((o) => !o)} className="flex min-w-0 flex-1 items-start gap-3 text-left">
          <ChevronRight className={`mt-1 size-4 shrink-0 text-muted transition-transform duration-200 ${open ? 'rotate-90' : ''}`} aria-hidden />
          <span className="min-w-0 flex-1">
            <span className="flex flex-wrap items-center gap-2">
              <span className="text-[15px] font-medium">{p.name}</span>
              {p.installed ? (
                <span className="rounded-full bg-[var(--add-bg)] px-2 py-px text-[11.5px] font-medium text-[var(--add-fg)]">installato{p.version ? ` · v${p.version}` : ''}</span>
              ) : (
                <span className="text-[12px] text-muted">{p.version ? `v${p.version} · ` : ''}disponibile</span>
              )}
              <span data-testid="origin-badge" className="rounded-full bg-hover px-1.5 py-px text-[11px] text-muted">
                {originTag(p.origin, p.location, marketOf(p.id))}
              </span>
            </span>
            {p.description && <span className="mt-0.5 block text-[13.5px] text-muted">{p.description}</span>}
            <span className={`mt-1 block ${mono}`}>
              {p.dir && p.origin === 'marketplace' ? `${p.dir} · da ${p.source}` : p.source}
              {p.author ? ` · di ${p.author}` : ''}
            </span>
          </span>
        </button>
        <div className="flex shrink-0 items-center gap-1">
          {busy ? (
            <span className="inline-flex items-center gap-1.5 px-3 py-1.5 text-[13px] text-muted">
              <RefreshCw className="size-3.5 animate-spin" aria-hidden /> {busy === 'install' ? 'Installo…' : busy === 'remove' ? 'Rimuovo…' : 'Aggiorno…'}
            </span>
          ) : p.installed ? (
            <>
              <button type="button" disabled title={p.origin === 'repo' ? 'Il plugin sta nel repo: è già all’ultima versione.' : 'Aggiornare un plugin da marketplace richiede la rete: in v1 non si fa da Cortex.'} className={pill}>
                <RefreshCw className="size-3.5" aria-hidden /> Aggiorna
              </button>
              <ConfirmButton
                label={
                  <>
                    <Trash2 className="size-3.5" aria-hidden /> Rimuovi
                  </>
                }
                question={`Tolgo «${p.name}» da .claude/settings.json?`}
                confirmLabel="Rimuovi"
                danger
                disabled={!writable}
                onConfirm={() => act('remove')}
                className={pill}
              />
            </>
          ) : (
            <ConfirmButton
              label={
                <>
                  <Download className="size-3.5" aria-hidden /> Installa
                </>
              }
              question={p.location === 'local' ? `Abilito «${p.name}» nel progetto (.claude/settings.json)?` : `Abilito «${p.name}» nel progetto? Claude Code lo scaricherà da ${p.source} al prossimo avvio.`}
              confirmLabel="Installa"
              disabled={!writable}
              onConfirm={() => act('install')}
              className={pillSolid}
            />
          )}
        </div>
      </div>
      {open && (
        <div className="fade-in grid gap-3 border-t border-line px-5 py-3.5 text-[13px] sm:grid-cols-2">
          {c ? (
            (
              [
                ['Agenti', c.agents],
                ['Skill', c.skills],
                ['Comandi', c.commands],
                ['Server MCP', c.mcp],
              ] as const
            )
              .filter(([, xs]) => xs.length > 0)
              .map(([t, xs]) => (
                <div key={t}>
                  <h3 className="mb-1 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">{t}</h3>
                  <p>{xs.join(', ')}</p>
                </div>
              ))
          ) : (
            <p className="text-muted sm:col-span-2">File non trovati su questo Mac (né nel repo né nella cache dei plugin di Claude Code): Cortex non li scarica.</p>
          )}
        </div>
      )}
    </li>
  )
}

function MarketView({ place, name, page }: { place: string; name: string; page: Extract<AgenticPage, { type: 'market' }> }) {
  const v = useAgentic((s) => s.markets[place])
  const error = useAgentic((s) => s.marketErrors[place] ?? null)
  const notice = useAgentic((s) => s.notices[place] ?? null)
  const go = useAgentic((s) => s.go)
  const [filter, setFilter] = useState<MarketFilter>('all')
  useEffect(() => {
    if (!v) void useAgentic.getState().loadMarkets(place)
  }, [v, place])
  const markets = v?.marketplaces ?? []
  const shownMarkets = page.market ? markets.filter((m) => m.id === page.market) : markets
  const plugins = shownMarkets.flatMap((m) => m.plugins).filter((p) => (filter === 'all' ? true : filter === 'installed' ? p.installed : !p.installed))
  const all = markets.flatMap((m) => m.plugins)
  return (
    <div data-testid="marketplace" className="flex h-full flex-col">
      <Header place={place} name={name} crumbs={['Marketplace']} />
      <Scroll>
        <h1 className="text-[26px] font-semibold tracking-tight">Marketplace</h1>
        <p className="mt-1 text-[14px] text-muted">
          {markets.length} marketplace per {name} · {all.filter((p) => p.installed).length} plugin installati nel progetto. Installa e Rimuovi scrivono solo <span className="font-mono text-[12.5px]">.claude/settings.json</span> del progetto, dopo una conferma.
        </p>
        {(error || notice) && (
          <p role="status" className="mt-3 rounded-xl border border-line bg-bubble px-4 py-2.5 text-[13px]">
            {error ?? notice}
          </p>
        )}
        <div className="mt-6 grid gap-6 lg:grid-cols-[260px_minmax(0,1fr)]">
          <nav aria-label="Marketplace configurati" className="space-y-1.5">
            <button type="button" aria-current={!page.market ? 'page' : undefined} onClick={() => go(place, { type: 'market' })} className={`block w-full rounded-2xl px-3.5 py-2.5 text-left ${!page.market ? 'bg-active' : 'hover:bg-hover'}`}>
              <span className="block text-[14.5px] font-medium">Tutti</span>
              <span className="block text-[12.5px] text-muted">{all.length} plugin</span>
            </button>
            {markets.map((m) => (
              <button key={m.id} type="button" aria-current={page.market === m.id ? 'page' : undefined} onClick={() => go(place, { type: 'market', market: m.id })} className={`block w-full rounded-2xl px-3.5 py-2.5 text-left ${page.market === m.id ? 'bg-active' : 'hover:bg-hover'}`}>
                <span className="flex items-center gap-2 text-[14.5px] font-medium">
                  <Store className="size-3.5 text-muted" aria-hidden /> {m.name}
                </span>
                <span className="block text-[12.5px] text-muted">
                  {m.plugins.length} plugin · {m.plugins.filter((p) => p.installed).length} installati
                </span>
                <span className="block truncate font-mono text-[11px] text-muted/80">{m.source}</span>
                {m.note && <span className="block text-[11.5px] text-muted">{m.note}</span>}
              </button>
            ))}
            {!markets.some((m) => m.inRepo) && (
              <p className="px-3 pt-2 text-[12.5px] leading-5 text-muted">
                Nessun marketplace nel repo: si aggiunge con <span className="font-mono">.claude-plugin/marketplace.json</span>.
              </p>
            )}
          </nav>
          <div>
            <div role="radiogroup" aria-label="Filtra i plugin" className="mb-3 inline-flex rounded-full bg-hover p-0.5 text-[12.5px]">
              {(
                [
                  ['all', 'Tutti'],
                  ['installed', `Installati · ${all.filter((p) => p.installed).length}`],
                  ['available', `Disponibili · ${all.filter((p) => !p.installed).length}`],
                ] as const
              ).map(([k, l]) => (
                <button key={k} type="button" role="radio" aria-checked={filter === k} onClick={() => setFilter(k)} className={`rounded-full px-3 py-0.5 ${filter === k ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}>
                  {l}
                </button>
              ))}
            </div>
            {!v && !error && <p className="text-muted">Leggo i marketplace…</p>}
            {v && plugins.length === 0 && <p className="rounded-2xl border border-dashed border-line px-4 py-6 text-center text-[14px] text-muted">Nessun plugin qui.</p>}
            <ul className="space-y-2.5">
              {plugins.map((p) => (
                <PluginCard key={p.id} place={place} p={p} focused={page.plugin === p.id} />
              ))}
            </ul>
          </div>
        </div>
      </Scroll>
    </div>
  )
}

/* ---------- Riquadro ---------- */

const MAP_PAGE: AgenticPage = { type: 'map' }

/** Il riquadro Agenti di un luogo (progetto o cartella di un bot). */
export function AgenticPane({ project: place }: { project: Project }) {
  const id = place.id
  const map = useAgentic((s) => s.maps[id])
  const error = useAgentic((s) => s.errors[id] ?? null)
  const page = useAgentic((s) => s.page[id]) ?? MAP_PAGE
  const api = useAgentic((s) => s.api)
  useEffect(() => {
    if (api) void useAgentic.getState().load(id)
  }, [api, id])
  if (page.type === 'agent') return <AgentDetailView key={page.path} place={id} name={place.name} path={page.path} />
  if (page.type === 'market') return <MarketView place={id} name={place.name} page={page} />
  if (page.type === 'pipeline' && !map?.bot) return <PipelinePage key={page.id} place={id} name={place.name} id={page.id} runId={page.run} node={page.node} />
  if (page.type === 'read' && !map?.bot) return <ReadWithAI place={place} />
  if (!map) {
    return (
      <div className="flex h-full flex-col">
        <Header place={id} name={place.name} crumbs={[]} />
        <Scroll>
          <p className="mt-10 text-center text-muted">{error ?? 'Leggo la cartella…'}</p>
        </Scroll>
      </div>
    )
  }
  return <SystemMap place={id} name={place.name} map={map} />
}
