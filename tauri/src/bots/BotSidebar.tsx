// The bot sidebar: like an area's, it follows the bot pane (T21c: no tabs of its own): the chats, the
// Knowledge sources of the bot folder, or the agentic map with runs, log and tasks beside Agents; then
// Enabled areas, Settings, Theme. And the Bots section in the area sidebar, with the same checkboxes
// and the counter.

import { useEffect, useState } from 'react'
import { Minus, Palette, Play, Plus, Settings2, Square } from 'lucide-react'
import { ChatList } from '../chat/ChatList'
import { KnowledgeSources } from '../files/KnowledgeSources'
import { openInPane } from '../files/FilesPane'
import type { BotTasks, BotView, Project, Proposal } from '../ipc/types'
import { useApp } from '../state/store'
import { useBotList, useBots } from '../state/bots'
import { useWork } from '../state/work'
import { useThemeFor } from '../themes/ThemeProvider'
import { ThemeMark } from '../themes/marks'
import { isBuiltIn, themeAttrs, themeName } from '../themes/theme'
import { botPlace, MODE_LABEL, stateLabel } from './model'
import { BotGlyph } from './BotIcon'
import { AgenticSide } from '../agentic/AgenticSide'
import { L, P, T } from '../ui/labels'
import { Sidebar2Frame } from '../shell/Sidebar2Frame'

export const heading = 'mb-1.5 text-[12.5px] font-semibold text-muted'
const pill = 'inline-flex items-center gap-1 rounded-full border border-line px-2.5 py-0.5 text-[12px] hover:bg-hover disabled:opacity-40'

/** The bot's runs, log, tasks and proposals. */
function BotWork({ v, place }: { v: BotView; place: Project }) {
  const api = useBots((s) => s.api)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const notice = useBots((s) => s.notice)
  const { runNow, stop } = useBots.getState()
  const [logs, setLogs] = useState<string[]>([])
  const [tasks, setTasks] = useState<BotTasks>({ received: [], sent: [] })
  const [proposals, setProposals] = useState<Proposal[]>([])
  const [title, setTitle] = useState('')
  const id = v.config.id
  const version = `${v.activity}:${v.lastActiveAt}`
  useEffect(() => {
    if (!api) return
    let live = true
    void Promise.all([api.botLogs(id), api.botTasks(id), api.botProposals(id)]).then(
      ([l, t, p]) => {
        if (!live) return
        setLogs(l)
        setTasks(t)
        setProposals(p)
      },
      () => undefined,
    )
    return () => {
      live = false
    }
  }, [api, id, version])
  const assign = async () => {
    if (!api || !title.trim()) return
    await api.assignTask(id, title.trim(), title.trim()).catch(() => undefined)
    setTitle('')
  }
  const pending = proposals.filter((p) => p.status === 'pending')
  return (
    <div className="space-y-5 text-[13px]">
      <section>
        <h3 className={heading}>{L.now}</h3>
        <p className="text-muted">
          {stateLabel(v)} · {MODE_LABEL[v.config.permissionMode]}
        </p>
        <div className="mt-2 flex gap-1.5">
          {v.activity === 'running' || v.activity === 'queued' ? (
            <button type="button" className={pill} onClick={() => void stop(id)}>
              <Square className="size-3" aria-hidden /> Stop
            </button>
          ) : (
            <button type="button" className={pill} disabled={!writable || v.config.paused || v.config.archived} onClick={() => void runNow(id)}>
              <Play className="size-3" aria-hidden /> Run now
            </button>
          )}
        </div>
        {notice && <p className="mt-1.5 text-[12px] text-muted">{notice}</p>}
      </section>
      {pending.length > 0 && (
        <section>
          <h3 className={heading}>{T.proposalsCount(pending.length)}</h3>
          <ul className="space-y-1">
            {pending.map((p) => (
              <li key={p.id} className="text-[12.5px] leading-5">
                {p.action}
                <span className="block text-muted">{p.reason}</span>
              </li>
            ))}
          </ul>
          <p className="mt-1 text-[12px] text-muted">They are approved from Attention.</p>
        </section>
      )}
      <section>
        <h3 className={heading}>{L.tasks}</h3>
        {tasks.received.length + tasks.sent.length === 0 && <p className="text-muted">None.</p>}
        <ul className="space-y-1">
          {[...tasks.received.map((t) => ({ t, dir: 'to do' })), ...tasks.sent.map((t) => ({ t, dir: 'handed off' }))].slice(0, 12).map(({ t, dir }) => (
            <li key={t.id} className="flex gap-2 text-[12.5px]">
              <span className="min-w-0 flex-1 truncate" title={t.title}>
                {t.title}
              </span>
              <span className="shrink-0 text-muted">
                {dir} · {t.status}
              </span>
            </li>
          ))}
        </ul>
        <form
          className="mt-2 flex gap-1.5"
          onSubmit={(e) => {
            e.preventDefault()
            void assign()
          }}
        >
          <input aria-label="New task" value={title} disabled={!writable} onChange={(e) => setTitle(e.target.value)} placeholder="Assign a task" className="min-w-0 flex-1 rounded-lg border border-line bg-bg px-2 py-0.5 text-[12.5px] outline-none" />
          <button type="submit" className={pill} disabled={!writable || !title.trim()}>
            Assign
          </button>
        </form>
      </section>
      <section>
        <h3 className={heading}>{L.log}</h3>
        {logs.length === 0 && <p className="text-muted">No runs yet.</p>}
        <ul>
          {logs.slice(0, 15).map((l) => (
            <li key={l}>
              <button type="button" title={l} onClick={() => openInPane(place.id, l)} className="w-full truncate rounded px-1 py-0.5 text-left text-[12.5px] hover:bg-hover">
                {l.replace(/^registro\//, '').replace(/\.md$/, '')}
              </button>
            </li>
          ))}
        </ul>
      </section>
    </div>
  )
}

/** Enabled projects: checkboxes, in sync with the Bots section of the project bar. */
function EnabledProjects({ v }: { v: BotView }) {
  const projects = useApp((s) => s.boot?.projects.projects ?? [])
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const setEnabled = useBots((s) => s.setEnabled)
  const on = (pid: string) => v.config.enabledProjects.some((x) => x.toUpperCase() === pid.toUpperCase())
  return (
    <section className="px-3 pb-2">
      <h3 className={`${heading} px-2`}>{L.enabledProjects}</h3>
      {projects.length === 0 && <p className="px-2 text-[12.5px] text-muted">{P.noAreas}</p>}
      {projects.map((p) => (
        <label key={p.id} className="flex items-center gap-2 rounded-lg px-2 py-0.5 text-[13px] hover:bg-hover">
          <input type="checkbox" aria-label={`Enable on ${p.name}`} disabled={!writable} checked={on(p.id)} onChange={(e) => void setEnabled(v.config.id, p.id, e.target.checked)} />
          <span className="truncate" title={p.name}>
            {p.name}
          </span>
        </label>
      ))}
    </section>
  )
}

function BotThemeRow({ v }: { v: BotView }) {
  const themes = useApp((s) => s.boot?.themes ?? [])
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const update = useBots((s) => s.update)
  const id = v.config.themeId ?? null
  const r = useThemeFor(id)
  const drawable = (t: { id: string; custom: boolean; tokens?: unknown }) => isBuiltIn(t.id) || (t.custom && !!t.tokens)
  return (
    <label className="relative flex items-center gap-2 rounded-lg px-3 py-1.5 text-[13px] hover:bg-hover" title="The bot theme: it applies to the pane and to this bar.">
      <Palette className="size-3.5 text-muted" aria-hidden />
      <span className="flex-1 text-muted">{L.theme}</span>
      <span className="flex items-center gap-1.5 text-fg">
        {r.look !== 'cortex' && <ThemeMark r={r} size={12} className="size-3" />}
        {id ? themeName(id, themes) : 'Same as the app'}
      </span>
      <select
        aria-label="Bot theme"
        disabled={!writable}
        value={id ?? ''}
        onChange={(e) => {
          const { themeId: _old, ...rest } = v.config
          void update(v.config.id, e.target.value ? { ...rest, themeId: e.target.value } : rest)
        }}
        className="absolute inset-0 cursor-pointer opacity-0 disabled:cursor-not-allowed"
      >
        <option value="">Same as the app</option>
        {themes.filter(drawable).map((t) => (
          <option key={t.id} value={t.id}>
            {t.name}
          </option>
        ))}
      </select>
    </label>
  )
}

export function BotSidebar({ v, open }: { v: BotView; open: boolean }) {
  const place = botPlace(v)
  const r = useThemeFor(v.config.themeId ?? null)
  // T21c: no tabs of its own: it follows the bot pane (the saved `sidebarTab` is only kept for older builds).
  const pane = useWork((s) => s.pane[place.id])
  const section = pane === 'files' ? 'files' : pane === 'agents' ? 'agents' : 'chat'
  return (
    <Sidebar2Frame open={open} theme={themeAttrs(r)}>
      {(width) => (
        <aside aria-label={L.botBar} style={{ width }} className="flex h-full flex-col">
          <div className="flex items-center gap-3 px-5 pt-5 pb-3">
            <BotGlyph symbol={v.config.symbol} color={v.config.color} size={34} />
            <div className="min-w-0">
              <h2 className="truncate text-[16px] font-semibold tracking-tight" title={v.config.name}>
                {v.config.name}
              </h2>
              <p className="truncate text-[12.5px] text-muted" title={v.config.role || 'bot'}>
                {v.config.role || 'bot'}
              </p>
            </div>
          </div>
          <div aria-label={L.botContents} role="region" data-testid="sidebar2-content" data-section={section} className="min-h-0 flex-1 overflow-y-auto px-5 pt-1 pb-4">
            {section === 'chat' ? (
              <ChatList projectId={place.id} />
            ) : section === 'agents' ? (
              <>
                <AgenticSide placeId={place.id} bot />
                <BotWork v={v} place={place} />
              </>
            ) : (
              <KnowledgeSources key={place.id} project={place} bot actions />
            )}
          </div>
          <div className="max-h-[35%] overflow-y-auto border-t border-line pt-2">
            <EnabledProjects v={v} />
          </div>
          <div className="border-t border-line px-2 pt-2 pb-3">
            <button
              type="button"
              data-nav
              onClick={() => useWork.getState().setPane(place.id, 'settings')}
              className="flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[13px] text-muted hover:bg-hover hover:text-fg"
            >
              <Settings2 className="size-3.5" aria-hidden /> {L.settings}
            </button>
            <BotThemeRow v={v} />
          </div>
        </aside>
      )}
    </Sidebar2Frame>
  )
}

/** Bots section in the area bar: bot checkboxes and «Bots: N of [– M +] running» (T21c; the queued
 *  count in the tooltip). */
export function ProjectBots({ project }: { project: Project }) {
  const bots = useBotList()
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const select = useApp((s) => s.select)
  const queue = useBots((s) => s.queues[project.id])
  const api = useBots((s) => s.api)
  const { setEnabled, setMaxBots, loadQueue } = useBots.getState()
  useEffect(() => {
    if (api) void loadQueue(project.id)
  }, [api, project.id, loadQueue])
  const live = bots.filter((b) => !b.config.archived)
  const on = (v: BotView) => v.config.enabledProjects.some((x) => x.toUpperCase() === project.id.toUpperCase())
  return (
    <section className="px-3 pb-2" aria-label={L.projectBots}>
      <h3 className={`${heading} px-2`}>{L.bots}</h3>
      {live.length === 0 && <p className="px-2 text-[12.5px] text-muted">No bots.</p>}
      {live.map((v) => (
        <div key={v.config.id} className="flex items-center gap-2 rounded-lg px-2 py-0.5 text-[13px] hover:bg-hover">
          <input type="checkbox" aria-label={T.botOnThisArea(v.config.name)} disabled={!writable} checked={on(v)} onChange={(e) => void setEnabled(v.config.id, project.id, e.target.checked)} />
          <button type="button" onClick={() => select({ kind: 'bot', id: v.config.id })} className="flex min-w-0 flex-1 items-center gap-1.5 text-left">
            <BotGlyph symbol={v.config.symbol} color={v.config.color} size={16} />
            <span className="truncate" title={v.config.name}>
              {v.config.name}
            </span>
          </button>
        </div>
      ))}
      {queue && (
        <p className="mt-1.5 flex min-w-0 items-center gap-1 px-2 text-[12px] whitespace-nowrap text-muted" data-testid="bot-queue" title={T.botsQueueHint(queue.running, queue.max, queue.queued)}>
          <span className="shrink-0">{T.botsRunningLead(queue.running)}</span>{' '}
          <button type="button" aria-label="One fewer" disabled={!writable || queue.max <= 1} onClick={() => void setMaxBots(project.id, queue.max - 1)} className="grid size-5 shrink-0 place-items-center rounded-full border border-line hover:bg-hover disabled:opacity-40">
            <Minus className="size-3" aria-hidden />
          </button>{' '}
          <span className="shrink-0 text-fg tabular-nums">{queue.max}</span>{' '}
          <button type="button" aria-label="One more" disabled={!writable || queue.max >= 10} onClick={() => void setMaxBots(project.id, queue.max + 1)} className="grid size-5 shrink-0 place-items-center rounded-full border border-line hover:bg-hover disabled:opacity-40">
            <Plus className="size-3" aria-hidden />
          </button>{' '}
          <span className="min-w-0 truncate">{P.botsRunningTail}</span>
        </p>
      )}
    </section>
  )
}
