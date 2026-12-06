// The bot sidebar: the same tabs as a project (Chat · Files · Agents) on the bot folder, with runs,
// log and tasks under Agents; then Enabled projects, Settings, Theme. And the Bots section in the
// project sidebar, with the same checkboxes and the queue line.

import { useEffect, useState } from 'react'
import { Minus, Palette, Play, Plus, Settings2, Square } from 'lucide-react'
import { ChatList } from '../chat/ChatList'
import { FileTree } from '../files/FileTree'
import { NewNoteMenu, openInPane, openQuickOpen } from '../files/FilesPane'
import type { BotTasks, BotView, Project, Proposal } from '../ipc/types'
import { useApp } from '../state/store'
import { useBotList, useBots } from '../state/bots'
import { useWork } from '../state/work'
import { useResume } from '../state/resume'
import { useThemeFor } from '../themes/ThemeProvider'
import { ThemeMark } from '../themes/marks'
import { isBuiltIn, themeAttrs, themeName } from '../themes/theme'
import { botPlace, MODE_LABEL, stateLabel } from './model'
import { BotGlyph } from './BotIcon'
import { AgenticSide } from '../agentic/AgenticSide'
import { L, SIDEBAR_TABS, T } from '../ui/labels'

type Tab = (typeof SIDEBAR_TABS)[number]['value']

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
              <span className="min-w-0 flex-1 truncate">{t.title}</span>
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
              <button type="button" onClick={() => openInPane(place.id, l)} className="w-full truncate rounded px-1 py-0.5 text-left text-[12.5px] hover:bg-hover">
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
      {projects.length === 0 && <p className="px-2 text-[12.5px] text-muted">No projects.</p>}
      {projects.map((p) => (
        <label key={p.id} className="flex items-center gap-2 rounded-lg px-2 py-0.5 text-[13px] hover:bg-hover">
          <input type="checkbox" aria-label={`Enable on ${p.name}`} disabled={!writable} checked={on(p.id)} onChange={(e) => void setEnabled(v.config.id, p.id, e.target.checked)} />
          <span className="truncate">{p.name}</span>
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
  // T11: the tab is kept per bot (and remembered on reopen).
  const tab: Tab = useResume((s) => s.sidebarTab[place.id] ?? 'chat')
  const setTab = (t: Tab) => useResume.getState().setSidebarTab(place.id, t)
  return (
    <div
      inert={!open}
      data-testid="sidebar2"
      data-open={open}
      {...themeAttrs(r)}
      className={`shrink-0 overflow-hidden border-line bg-side transition-[width] duration-200 ease-out ${open ? 'w-[280px] border-r' : 'w-0'}`}
    >
      <aside aria-label={L.botBar} className="flex h-full w-[280px] flex-col">
        <div className="flex items-center gap-3 px-5 pt-5 pb-3">
          <BotGlyph symbol={v.config.symbol} color={v.config.color} size={34} />
          <div className="min-w-0">
            <h2 className="truncate text-[16px] font-semibold tracking-tight">{v.config.name}</h2>
            <p className="truncate text-[12.5px] text-muted">{v.config.role || 'bot'}</p>
          </div>
        </div>
        <div className="px-4 pb-2">
          <div role="tablist" aria-label={L.botSections} className="flex rounded-full bg-hover p-0.5">
            {SIDEBAR_TABS.map((t) => (
              <button
                key={t.value}
                type="button"
                role="tab"
                aria-selected={tab === t.value}
                onClick={() => setTab(t.value)}
                className={`flex-1 rounded-full px-2.5 py-1 text-[12.5px] transition-colors duration-150 ${tab === t.value ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
              >
                {t.label}
              </button>
            ))}
          </div>
        </div>
        <div role="tabpanel" className="min-h-0 flex-1 overflow-y-auto px-5 pt-4 pb-4">
          {tab === 'chat' ? (
            <ChatList projectId={place.id} />
          ) : tab === 'agents' ? (
            <>
              <AgenticSide placeId={place.id} bot />
              <BotWork v={v} place={place} />
            </>
          ) : (
            <div>
              <div className="mb-2 flex items-center gap-1">
                <button type="button" onClick={openQuickOpen} className="flex flex-1 items-center gap-2 rounded-lg px-2 py-1 text-left text-[12.5px] text-muted hover:bg-hover hover:text-fg">
                  <span data-nav>{L.quickOpen}</span> <kbd className="rounded bg-hover px-1 font-sans text-[11px]">⌘P</kbd>
                </button>
                <NewNoteMenu project={place} compact />
              </div>
              <FileTree key={place.id} projectId={place.id} projectName={place.name} compact onOpen={(p) => openInPane(place.id, p)} />
            </div>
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
    </div>
  )
}

/** Bots section in the project bar: bot checkboxes and «Concurrent bots: N of [– M +] · queued: K». */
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
          <input type="checkbox" aria-label={`${v.config.name} on this project`} disabled={!writable} checked={on(v)} onChange={(e) => void setEnabled(v.config.id, project.id, e.target.checked)} />
          <button type="button" onClick={() => select({ kind: 'bot', id: v.config.id })} className="flex min-w-0 flex-1 items-center gap-1.5 text-left">
            <BotGlyph symbol={v.config.symbol} color={v.config.color} size={16} />
            <span className="truncate">{v.config.name}</span>
          </button>
        </div>
      ))}
      {queue && (
        <p className="mt-1.5 flex items-center gap-1 px-2 text-[12px] text-muted" data-testid="bot-queue">
          Concurrent bots: {queue.running} of{' '}
          <button type="button" aria-label="One fewer" disabled={!writable || queue.max <= 1} onClick={() => void setMaxBots(project.id, queue.max - 1)} className="grid size-5 place-items-center rounded-full border border-line hover:bg-hover disabled:opacity-40">
            <Minus className="size-3" aria-hidden />
          </button>
          <span className="text-fg tabular-nums">{` ${queue.max} `}</span>
          <button type="button" aria-label="One more" disabled={!writable || queue.max >= 10} onClick={() => void setMaxBots(project.id, queue.max + 1)} className="grid size-5 place-items-center rounded-full border border-line hover:bg-hover disabled:opacity-40">
            <Plus className="size-3" aria-hidden />
          </button>{' '}
          · queued: {queue.queued}
        </p>
      )}
    </section>
  )
}
