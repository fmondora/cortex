// The pane's Agents tab (T6, plan §5.4): the map of the agentic system really found in the folder
// (project or bot), an agent's detail and the Marketplace explorer. On top, «Running now» for that
// place. No fake data: everything comes from Rust.

import { Children, useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  AlertTriangle,
  Bot as BotIcon,
  ChevronLeft,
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
import { McpScope } from '../mcp/McpScope'
import type { AgentDef, AgentDetail, AgenticMap, McpServer, Platform, PluginInfo, Project, RecentRun, RunningItem, UsedBy } from '../ipc/types'
import { detailKey, useAgentic, type AgenticPage } from '../state/agentic'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P, T } from '../ui/labels'
import { useChats } from '../state/chats'
import { useBotList } from '../state/bots'
import { ConfirmButton } from '../shell/ConfirmButton'
import { RunningList } from '../attention/RunningList'
import { starterLabel } from '../attention/model'
import { botIdOf, isBotPlace } from '../bots/model'
import { PipelinePage } from '../pipelines/PipelinePane'
import { ReadWithAI } from '../pipelines/ReadWithAI'
import { marketOf, originTag } from './origin'
import { splitPath } from '../ui/platform'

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

/** Above the Agents pages. Breadcrumbs start from the level below the tab: there are none on the Map,
 *  below it there is only the way back to the Map (the page name is already in the title, not repeated). */
export function Header({ place, back, onMarket }: { place: string; back: boolean; onMarket?: () => void }) {
  const go = useAgentic((s) => s.go)
  const loading = useAgentic((s) => s.loading[place] ?? false)
  return (
    <div className="flex items-center gap-3 border-b border-line px-6 py-2.5 text-[13px] text-muted">
      <nav aria-label={L.path} className="flex min-w-0 flex-1 items-center gap-1">
        {back && (
          <button type="button" data-crumb onClick={() => go(place, { type: 'map' })} className="inline-flex min-w-0 items-center gap-1 truncate hover:text-fg hover:underline">
            <ChevronLeft className="size-3.5 shrink-0" aria-hidden />
            {L.map}
          </button>
        )}
      </nav>
      <button type="button" onClick={() => void useAgentic.getState().load(place)} className={pill} aria-label="Reread the folder">
        <RefreshCw className={`size-3.5 ${loading ? 'animate-spin' : ''}`} aria-hidden /> Reread
      </button>
      {onMarket && (
        <button type="button" onClick={onMarket} className={pill}>
          <Store className="size-3.5" aria-hidden /> {L.marketplace}
        </button>
      )}
    </div>
  )
}

/* ---------- Map ---------- */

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
              {all ? 'Fewer' : `${list.length - 6} more`}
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
  /** Origin and location (T9), as a separate badge. */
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
            <AlertTriangle className="size-3" aria-hidden /> warning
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
  const state = probe === 'running' ? 'testing…' : result ? (result.ok ? 'connected' : 'error') : 'not tested'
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
          {m.envKeys.length > 0 && <p className="text-[12px] text-muted">Variables: {m.envKeys.join(', ')} (values not shown)</p>}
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
                  <Plug className="size-3.5" aria-hidden /> Test the connection
                </>
              }
              question={T.tryInAreaFolder(m.command.split(' ')[0])}
              confirmLabel="Start and test"
              disabled={probe === 'running' || !writable}
              onConfirm={() => void useAgentic.getState().probe(place, m.id)}
              className={pill}
            />
          ) : (
            <p className="text-[12px] text-muted">Remote server: no test (Cortex does not use the network).</p>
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
      <h2 className="mb-2 text-[13px] font-semibold tracking-tight">{T.usesInEnabledAreas(enabled.length)}</h2>
      {enabled.length === 0 ? (
        <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">{P.noEnabledAreas}</p>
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
                <span className="text-[12.5px] text-muted">Map of {p.name}</span>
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
    !map.instructions.length && 'Instructions',
    !map.agents.length && 'Agents',
    !map.commands.length && 'Commands',
    !map.skills.length && 'Skill',
    !map.hooks.length && 'Hook',
    !map.mcp.length && 'Server MCP',
  ].filter(Boolean) as string[]
  const uniq = <T,>(xs: T[]) => [...new Set(xs)]

  return (
    <div data-testid="agentic-map" className="flex h-full flex-col">
      <Header place={place} back={false} onMarket={map.bot ? undefined : () => go(place, { type: 'market' })} />
      <Scroll>
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div className="min-w-0">
            <h1 className="text-[26px] font-semibold tracking-tight">{map.bot ? T.folderTitle(name) : T.agenticTitle(name)}</h1>
            <p className="mt-1 text-[14px] text-muted">
              Found in <span className="font-mono text-[12.5px] break-all text-fg">{map.root}/</span>
              {!empty && ' · with the file each thing comes from.'}
            </p>
          </div>
          <div className="flex items-center gap-2">
            {map.platforms.length > 0 && <Plats list={map.platforms} />}
            <span className="text-[12px] text-muted tabular-nums" title="Scan time">
              {map.elapsedMs.toFixed(0)} ms
            </span>
          </div>
        </div>

        <section aria-label={L.runningNow} data-testid="running-strip" className="mt-6 rounded-2xl border border-line bg-panel/60 px-4 py-3">
          <h2 className="mb-2 text-[12.5px] font-semibold text-muted">{L.runningNow}</h2>
          <RunningList filter={filter} emptyText="Nothing running here right now." />
        </section>

        {map.truncated && <p className="mt-4 text-[13px] text-muted">Very large folder: the scan stopped at its limits, something may be missing.</p>}

        {empty ? (
          <div className="view-enter mx-auto mt-14 max-w-[480px] pb-10 text-center" data-testid="agentic-empty">
            <span className="mx-auto grid size-14 place-items-center rounded-full bg-hover">
              <Sparkles className="size-6 text-muted" aria-hidden />
            </span>
            <p className="mt-5 text-[20px] font-medium tracking-tight">No agentic system found</p>
            <p className="mt-2 text-[15px] leading-7 text-muted">
              There are no instructions, agents or MCP servers here. Add a <span className="font-mono text-[13.5px] text-fg">CLAUDE.md</span> or an agent in <span className="font-mono text-[13.5px] text-fg">.claude/agents/</span>, and it will appear on this map.
            </p>
            {!map.bot && (
              <button type="button" onClick={() => go(place, { type: 'market' })} className={`${pill} mt-5`}>
                <Store className="size-3.5" aria-hidden /> Or look at the Marketplace
              </button>
            )}
          </div>
        ) : (
          <>
            <div className="mt-6 grid grid-cols-[repeat(auto-fill,minmax(330px,1fr))] gap-3">
              {map.instructions.length > 0 && (
                <MapCard id="instructions" icon={FileText} title="Instructions" count={map.instructions.length} sources={map.bot ? ['SOUL.md', 'istruzioni/', 'CLAUDE.md'] : ['CLAUDE.md', 'AGENTS.md', '.cursor/rules/']} plats={uniq(map.instructions.flatMap((i) => i.platforms))}>
                  {map.instructions.map((i) => (
                    <Row key={i.path} title={i.name} sub={i.summary} path={i.path} plats={i.platforms} tag={i.nested ? 'nested' : `${i.lines} lines`} />
                  ))}
                </MapCard>
              )}
              {map.agents.length > 0 && (
                <MapCard id="agents" icon={BotIcon} title="Agents" count={map.agents.length} sources={['.claude/agents/', '.qwen/agents/', 'plugin']} plats={uniq(map.agents.flatMap((a) => a.platforms))}>
                  {map.agents.map((a) => (
                    <Row
                      key={a.path}
                      title={a.name}
                      sub={a.description}
                      path={a.plugin ? `plugin ${a.plugin}` : a.path}
                      plats={a.platforms}
                      origin={a.origin === 'repo' && a.location === 'local' ? undefined : originTag(a.origin, a.location, marketOf(a.plugin))}
                      tag={a.toVerify ? 'to be verified' : (a.model ?? undefined)}
                      warn={a.warnings.join(' ') || undefined}
                      onClick={() => toAgent(a)}
                    />
                  ))}
                </MapCard>
              )}
              {map.commands.length > 0 && (
                <MapCard id="commands" icon={SquareSlash} title="Commands" count={map.commands.length} sources={['.claude/commands/', 'plugin']} plats={uniq(map.commands.flatMap((c) => c.platforms))}>
                  {map.commands.map((c) => (
                    <Row key={c.path} title={`/${c.name}`} sub={c.description} path={c.plugin ? `plugin ${c.plugin}` : c.path} warn={warnOf(c.path)} />
                  ))}
                </MapCard>
              )}
              {map.skills.length > 0 && (
                <MapCard id="skills" icon={Sparkles} title="Skill" count={map.skills.length} sources={['.claude/skills/', 'plugin skills']} plats={['claude']}>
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
                <MapCard id="mcp" icon={Plug} title="MCP servers" count={map.mcp.length} sources={['.mcp.json', '.cursor/mcp.json', 'plugin']} plats={uniq(map.mcp.flatMap((m) => m.platforms))}>
                  {map.mcp.map((m) => (
                    <McpRow key={m.id} place={place} m={m} />
                  ))}
                </MapCard>
              )}
              {!map.bot && (
                <MapCard
                  id="plugins"
                  icon={Package}
                  title="Plugins and Marketplace"
                  count={map.plugins.length}
                  sources={[map.marketplaceFile ?? 'no marketplace in the repo', 'enabledPlugins in .claude/settings.json']}
                  action={
                    <button type="button" onClick={() => go(place, { type: 'market' })} className={pill}>
                      <Store className="size-3.5" aria-hidden /> Open the Marketplace
                    </button>
                  }
                >
                  {map.plugins.length === 0 && <li className="px-3 py-2 text-[13px] text-muted">{P.noPluginsInArea}</li>}
                  {map.plugins.map((p) => (
                    <Row
                      key={p.id}
                      title={p.name}
                      sub={p.description || (p.location === 'missing' ? 'Files not found on this Mac (neither in the repo nor in the Claude Code plugin cache).' : undefined)}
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
                  title="Pipelines · agentic cooperation"
                  count={map.pipelines.length}
                  sources={['.cortex/pipelines/']}
                  action={
                    <button type="button" onClick={() => go(place, { type: 'read' })} className={pill}>
                      <WandSparkles className="size-3.5" aria-hidden /> {L.readWithAI}
                    </button>
                  }
                >
                  {map.pipelines.length === 0 && <li className="px-3 py-2 text-[13px] text-muted">No pipelines. “{L.readWithAI}” proposes one from the agents that are there.</li>}
                  {map.pipelines.map((p) => (
                    <Row key={p.id} title={p.name} sub={`${p.steps} ${p.steps === 1 ? 'step' : 'steps'} · ${p.gates} ${p.gates === 1 ? 'gate' : 'gates'}`} path={p.path} onClick={() => go(place, { type: 'pipeline', id: p.id })} />
                  ))}
                </MapCard>
              )}
            </div>
            {missing.length > 0 && <p className="mt-4 px-1 text-[13px] text-muted">Not found here: {missing.join(', ')}.</p>}
          </>
        )}

        {map.warnings.length > 0 && (
          <section className="mt-6">
            <button type="button" aria-expanded={showWarnings} onClick={() => setShowWarnings((x) => !x)} className={pill}>
              <AlertTriangle className="size-3.5" aria-hidden /> Warnings · {map.warnings.length}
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

/* ---------- Agent detail ---------- */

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

const KIND_LABEL: Record<UsedBy['kind'], string> = { chat: 'chat', bot: 'bot', session: 'Session', pipeline: 'pipeline', agent: 'agent' }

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

const STATUS_LABEL: Record<RecentRun['status'], string> = { running: 'running', done: 'done', failed: 'failed', stopped: 'stopped', ended: 'ended' }

function when(iso: string | null) {
  if (!iso) return ''
  const d = new Date(iso)
  return d.toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })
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
    <Block title="Configuration" hint={d.editable ? 'The frontmatter read from the file; the raw file on the right can be edited.' : 'Read-only (plugin, large file or protected folder).'}>
      {banner && (
        <div role="alert" data-testid="agent-conflict" className="mb-3 flex flex-wrap items-center gap-3 rounded-2xl border border-[var(--del-fg)]/40 bg-[var(--del-bg)] px-4 py-2.5 text-[13.5px]">
          <AlertTriangle className="size-4 shrink-0 text-[var(--del-fg)]" aria-hidden />
          <span className="min-w-0 flex-1">The file changed on disk while you were editing it: nothing was overwritten.</span>
          <button type="button" onClick={() => void reloadAgent(place, d.agent.path)} className={pill}>
            Reload from disk
          </button>
          <ConfirmButton label="Keep mine" question="Overwrite the file on disk with your version?" confirmLabel="Overwrite" danger onConfirm={() => void saveAgent(place, d.agent.path, true)} className={pill} />
        </div>
      )}
      <div className="grid gap-3 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
        <dl data-verbatim className="rounded-2xl border border-line bg-panel px-4 py-2">
          {d.fields.length === 0 && <p className="py-2 text-[13px] text-muted">No frontmatter.</p>}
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
                  {L.cancel}
                </button>
                <ConfirmButton label={L.save} question={`Save ${splitPath(d.agent.path).pop()}?`} confirmLabel={L.save} disabled={saving} onConfirm={() => void saveAgent(place, d.agent.path)} className={pillSolid} />
              </>
            )}
          </div>
          <textarea
            data-verbatim
            value={raw}
            readOnly={!d.editable}
            onChange={(e) => setDraft(place, d.agent.path, e.target.value)}
            spellCheck={false}
            aria-label={`Raw file of ${d.agent.name}`}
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

function AgentDetailView({ place, path }: { place: string; path: string }) {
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
        <Header place={place} back />
        <Scroll>{error ? <p className="mt-10 text-center text-muted">{error}</p> : <p className="mt-10 text-center text-muted">Reading the agent…</p>}</Scroll>
      </div>
    )
  }
  const a = d.agent
  const needle = q.trim().toLowerCase()
  const memories = d.memories.filter((m) => !needle || m.text.toLowerCase().includes(needle))
  const names = bots.map((b) => ({ id: b.config.id, name: b.config.name }))
  return (
    <div data-testid="agent-detail" className="flex h-full flex-col">
      <Header place={place} back onMarket={isBotPlace(place) ? undefined : () => go(place, { type: 'market' })} />
      <Scroll>
        <div className="flex flex-wrap items-start gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-hover">
            <BotIcon className="size-5 text-accent" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <h1 className="flex flex-wrap items-center gap-2 text-[24px] font-semibold tracking-tight">
              {a.name}
              <Plats list={a.platforms} />
              {a.toVerify && <span className="rounded-full bg-hover px-2 py-px text-[11.5px] text-muted">format to be verified</span>}
            </h1>
            <p className="mt-1 text-[15px] leading-7 text-muted">{a.description}</p>
          </div>
        </div>

        <ConfigBlock place={place} d={d} />

        <div className="grid gap-x-6 lg:grid-cols-2">
          <Block title="Provenance">
            <div className="rounded-2xl border border-line bg-panel px-4 py-3.5">
              {d.provenance.kind === 'plugin' ? (
                <>
                  <p className="text-[14.5px]">
                    From plugin <span className="font-medium">{d.provenance.plugin}</span>
                    {d.provenance.marketplace && (
                      <>
                        {' '}
                        of marketplace <span className="font-medium">{d.provenance.marketplace}</span>
                      </>
                    )}
                  </p>
                  <p className="mt-1 flex flex-wrap gap-1.5 text-[12px]" data-testid="provenance-tags">
                    <span className="rounded-full bg-hover px-2 py-px text-muted" data-origin={d.provenance.origin}>
                      Origin: {d.provenance.origin === 'repo' ? 'repo' : `marketplace ${d.provenance.marketplace ?? ''}`.trim()}
                    </span>
                    <span className="rounded-full bg-hover px-2 py-px text-muted" data-location={d.provenance.location}>
                      Location: {d.provenance.location === 'local' ? 'this Mac' : d.provenance.location === 'remote' ? 'remote' : 'not on this Mac'}
                    </span>
                  </p>
                  <p className={`${mono} mt-0.5`}>{d.provenance.path}</p>
                  <button type="button" onClick={() => go(place, { type: 'market', market: d.provenance.marketplace ?? undefined, plugin: a.plugin ?? undefined })} className={`${pill} mt-2`}>
                    <Store className="size-3.5" aria-hidden /> View in the Marketplace
                  </button>
                </>
              ) : (
                <>
                  <p className="text-[14.5px]">File in the repo</p>
                  <p className={`${mono} mt-0.5`}>{d.provenance.path}</p>
                  <p className="mt-1 text-[12.5px] text-muted">Edited here, versioned with the code.</p>
                </>
              )}
            </div>
          </Block>
          <Block title={`Used by · ${d.usedBy.length}`} hint="Chats, bots, Sessions and pipelines that mention it by name.">
            <ul className="rounded-2xl border border-line bg-panel p-1.5" data-testid="used-by">
              {d.usedBy.length === 0 && <li className="px-3 py-2 text-[13.5px] text-muted">Nobody mentions it, for now.</li>}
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

        {!isBotPlace(place) && (
          <Block title={L.mcpScopeTitle}>
            <div className="rounded-2xl border border-line bg-panel px-4 py-3.5">
              <McpScope agentKey={`agent:${place.toUpperCase()}:${path}`} />
            </div>
          </Block>
        )}

        <Block
          title={`Memories · ${d.memories.length}`}
          hint={d.memories.length ? `In ${[...new Set(d.memories.map((m) => m.path))].join(', ')}` : undefined}
          action={
            d.memories.length > 0 && (
              <label className="flex items-center gap-2 rounded-full border border-line bg-panel px-3 py-1">
                <Search className="size-3.5 text-muted" aria-hidden />
                <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search the memories…" aria-label="Search the memories" className="w-44 bg-transparent text-[13px] focus:outline-none" />
                {q && (
                  <button type="button" onClick={() => setQ('')} aria-label="Clear the search">
                    <X className="size-3 text-muted" aria-hidden />
                  </button>
                )}
              </label>
            )
          }
        >
          {d.memories.length === 0 ? (
            <p className="rounded-2xl border border-dashed border-line px-4 py-3 text-[13.5px] text-muted">{d.memoryNote ?? 'No memories.'}</p>
          ) : (
            <ul className="space-y-1.5" data-testid="memories">
              {memories.length === 0 && <li className="px-1 text-[13.5px] text-muted">No memory contains “{q}”.</li>}
              {memories.map((m) => (
                <li key={`${m.path}:${m.line}`} className="flex items-baseline gap-3 rounded-2xl border border-line bg-panel px-4 py-2.5">
                  <span className={`${mono} w-14 shrink-0`}>l. {m.line}</span>
                  <span className="min-w-0 flex-1 text-[14px] leading-6">{highlight(m.text, needle)}</span>
                </li>
              ))}
            </ul>
          )}
        </Block>

        <Block title="Recent runs" hint="From this launch's «running» log, from the Sessions and from the log of the bots that mention it.">
          {d.runs.length === 0 ? (
            <p className="text-[13.5px] text-muted">No runs yet.</p>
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
                <span className="rounded-full bg-[var(--add-bg)] px-2 py-px text-[11.5px] font-medium text-[var(--add-fg)]">installed{p.version ? ` · v${p.version}` : ''}</span>
              ) : (
                <span className="text-[12px] text-muted">{p.version ? `v${p.version} · ` : ''}available</span>
              )}
              <span data-testid="origin-badge" className="rounded-full bg-hover px-1.5 py-px text-[11px] text-muted">
                {originTag(p.origin, p.location, marketOf(p.id))}
              </span>
            </span>
            {p.description && <span className="mt-0.5 block text-[13.5px] text-muted">{p.description}</span>}
            <span className={`mt-1 block ${mono}`}>
              {p.dir && p.origin === 'marketplace' ? `${p.dir} · from ${p.source}` : p.source}
              {p.author ? ` · by ${p.author}` : ''}
            </span>
          </span>
        </button>
        <div className="flex shrink-0 items-center gap-1">
          {busy ? (
            <span className="inline-flex items-center gap-1.5 px-3 py-1.5 text-[13px] text-muted">
              <RefreshCw className="size-3.5 animate-spin" aria-hidden /> {busy === 'install' ? 'Installing…' : busy === 'remove' ? 'Removing…' : 'Updating…'}
            </span>
          ) : p.installed ? (
            <>
              <button type="button" disabled title={p.origin === 'repo' ? 'The plugin lives in the repo: it is already at the latest version.' : 'Updating a marketplace plugin needs the network: in v1 Cortex does not do it.'} className={pill}>
                <RefreshCw className="size-3.5" aria-hidden /> Update
              </button>
              <ConfirmButton
                label={
                  <>
                    <Trash2 className="size-3.5" aria-hidden /> {L.remove}
                  </>
                }
                question={`Remove “${p.name}” from .claude/settings.json?`}
                confirmLabel={L.remove}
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
                  <Download className="size-3.5" aria-hidden /> Install
                </>
              }
              question={p.location === 'local' ? T.enablePluginLocal(p.name) : T.enablePluginRemote(p.name, p.source)}
              confirmLabel="Install"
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
                ['Agents', c.agents],
                ['Skills', c.skills],
                ['Commands', c.commands],
                ['MCP servers', c.mcp],
              ] as const
            )
              .filter(([, xs]) => xs.length > 0)
              .map(([t, xs]) => (
                <div key={t}>
                  <h3 className="mb-1 text-[12.5px] font-semibold text-muted">{t}</h3>
                  <p>{xs.join(', ')}</p>
                </div>
              ))
          ) : (
            <p className="text-muted sm:col-span-2">Files not found on this Mac (neither in the repo nor in the Claude Code plugin cache): Cortex does not download them.</p>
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
      <Header place={place} back />
      <Scroll>
        <h1 className="text-[26px] font-semibold tracking-tight">{L.marketplace}</h1>
        <p className="mt-1 text-[14px] text-muted">
          {markets.length} {markets.length === 1 ? 'marketplace' : 'marketplaces'} for {name} · {T.pluginsInstalledInArea(all.filter((p) => p.installed).length)} {P.marketWritesOnly} <span className="font-mono text-[12.5px]">.claude/settings.json</span>, after a confirmation.
        </p>
        {(error || notice) && (
          <p role="status" className="mt-3 rounded-xl border border-line bg-bubble px-4 py-2.5 text-[13px]">
            {error ?? notice}
          </p>
        )}
        <div className="mt-6 grid gap-6 lg:grid-cols-[260px_minmax(0,1fr)]">
          <nav aria-label={L.configuredMarketplaces} className="space-y-1.5">
            <button type="button" aria-current={!page.market ? 'page' : undefined} onClick={() => go(place, { type: 'market' })} className={`block w-full rounded-2xl px-3.5 py-2.5 text-left ${!page.market ? 'bg-active' : 'hover:bg-hover'}`}>
              <span className="block text-[14.5px] font-medium">All</span>
              <span className="block text-[12.5px] text-muted">{all.length} {all.length === 1 ? 'plugin' : 'plugins'}</span>
            </button>
            {markets.map((m) => (
              <button key={m.id} type="button" aria-current={page.market === m.id ? 'page' : undefined} onClick={() => go(place, { type: 'market', market: m.id })} className={`block w-full rounded-2xl px-3.5 py-2.5 text-left ${page.market === m.id ? 'bg-active' : 'hover:bg-hover'}`}>
                <span className="flex items-center gap-2 text-[14.5px] font-medium">
                  <Store className="size-3.5 text-muted" aria-hidden /> {m.name}
                </span>
                <span className="block text-[12.5px] text-muted">
                  {m.plugins.length} {m.plugins.length === 1 ? 'plugin' : 'plugins'} · {m.plugins.filter((p) => p.installed).length} installed
                </span>
                <span className="block truncate font-mono text-[11px] text-muted/80">{m.source}</span>
                {m.note && <span className="block text-[11.5px] text-muted">{m.note}</span>}
              </button>
            ))}
            {!markets.some((m) => m.inRepo) && (
              <p className="px-3 pt-2 text-[12.5px] leading-5 text-muted">
                No marketplace in the repo: add one with <span className="font-mono">.claude-plugin/marketplace.json</span>.
              </p>
            )}
          </nav>
          <div>
            <div role="radiogroup" aria-label="Filter the plugins" className="mb-3 inline-flex rounded-full bg-hover p-0.5 text-[12.5px]">
              {(
                [
                  ['all', 'All'],
                  ['installed', `Installed · ${all.filter((p) => p.installed).length}`],
                  ['available', `Available · ${all.filter((p) => !p.installed).length}`],
                ] as const
              ).map(([k, l]) => (
                <button key={k} type="button" role="radio" aria-checked={filter === k} onClick={() => setFilter(k)} className={`rounded-full px-3 py-0.5 ${filter === k ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}>
                  {l}
                </button>
              ))}
            </div>
            {!v && !error && <p className="text-muted">Reading the marketplaces…</p>}
            {v && plugins.length === 0 && <p className="rounded-2xl border border-dashed border-line px-4 py-6 text-center text-[14px] text-muted">No plugins here.</p>}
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

/* ---------- Pane ---------- */

const MAP_PAGE: AgenticPage = { type: 'map' }

/** The Agents pane of a place (project or bot folder). */
export function AgenticPane({ project: place }: { project: Project }) {
  const id = place.id
  const map = useAgentic((s) => s.maps[id])
  const error = useAgentic((s) => s.errors[id] ?? null)
  const page = useAgentic((s) => s.page[id]) ?? MAP_PAGE
  const api = useAgentic((s) => s.api)
  useEffect(() => {
    if (api) void useAgentic.getState().load(id)
  }, [api, id])
  if (page.type === 'agent') return <AgentDetailView key={page.path} place={id} path={page.path} />
  if (page.type === 'market') return <MarketView place={id} name={place.name} page={page} />
  if (page.type === 'pipeline' && !map?.bot) return <PipelinePage key={page.id} place={id} id={page.id} runId={page.run} node={page.node} />
  if (page.type === 'read' && !map?.bot) return <ReadWithAI place={place} />
  if (!map) {
    return (
      <div className="flex h-full flex-col">
        <Header place={id} back={false} />
        <Scroll>
          <p className="mt-10 text-center text-muted">{error ?? 'Reading the folder…'}</p>
        </Scroll>
      </div>
    )
  }
  return <SystemMap place={id} name={place.name} map={map} />
}
