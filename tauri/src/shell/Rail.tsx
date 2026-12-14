// Bar 1, narrow (76 px): Attention, Running, Projects (squares), Bots (round), Settings.
// It always keeps the app's theme.

import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Activity, Bell, Check, FolderX, LayoutGrid, PanelLeftClose, PanelLeftOpen, Plus, Settings as SettingsIcon, Sparkles } from 'lucide-react'
import type { Project } from '../ipc/types'
import { useApp } from '../state/store'
import { useAttention } from '../state/attention'
import { useCortex } from '../state/cortex'
import { badgeCount, runningSummary } from '../attention/model'
import { useBotList, useBots } from '../state/bots'
import { railBots, stateLabel } from '../bots/model'
import { BotGlyph, StatusDot } from '../bots/BotIcon'
import { ThemeMark } from '../themes/marks'
import { useAppTheme } from '../themes/ThemeProvider'
import { Settings } from './Settings'
import { L, P, T } from '../ui/labels'
import { AreaMark } from './AreaMark'
import { AreaIconPicker } from './AreaIconPicker'
import { useAreaIcon, useAreaIcons } from '../state/areaIcons'
import { updateFound, useUpdates } from '../state/updates'
import { About } from './About'
import { shortcutText } from '../ui/platform'
import { useWork } from '../state/work'
import { ActivityDot } from '../ui/ActivityDot'
import { areaActivity, areaActivitySummary } from './areaActivity'
import { agentLabel, defaultAgentOf, useChatAgents } from '../chat/agents'
import { AgentMenu, useAgentChoices } from '../chat/AgentPicker'

export { initials } from './AreaMark'

function RailDivider({ label }: { label: string }) {
  return (
    <div className="mt-3 mb-1 w-full px-3" role="separator" aria-label={label}>
      <div className="h-px bg-line" />
      <p className="mt-1.5 text-center text-[10.5px] font-medium text-muted/80" aria-hidden>
        {label}
      </p>
    </div>
  )
}

function RailButton({
  label,
  short,
  active,
  onClick,
  badge,
  children,
  testId,
  tooltip,
}: {
  label: string
  /** T12: a tooltip that says more than the label (the «Running» summary). */
  tooltip?: string
  short: string
  active: boolean
  onClick(): void
  badge?: ReactNode
  children: ReactNode
  testId?: string
}) {
  return (
    <button type="button" title={tooltip ?? label} aria-label={label} aria-current={active ? 'page' : undefined} onClick={onClick} data-testid={testId} data-label={short} className="group relative flex w-full flex-col items-center gap-1 px-1.5 py-1">
      <span
        aria-hidden
        className={`absolute top-1/2 left-0 w-1 -translate-y-1/2 rounded-r-full bg-fg transition-[height,opacity] duration-200 ${active ? 'h-7 opacity-100' : 'h-2 opacity-0 group-hover:opacity-40'}`}
      />
      <span
        className={`relative grid size-10 place-items-center transition-[background-color,color,border-radius] duration-200 ${
          active ? 'rounded-xl bg-accent text-on-accent' : 'rounded-2xl bg-hover text-fg group-hover:rounded-xl group-hover:bg-active'
        }`}
      >
        {children}
        {badge}
      </span>
      <span aria-hidden className={`max-w-full truncate text-[10.5px] leading-tight ${active ? 'font-medium text-fg' : 'text-muted'}`}>
        {short}
      </span>
    </button>
  )
}

/** The small number on the icon: filled if something is urgent. */
function Count({ n, strong, testId }: { n: number; strong?: boolean; testId: string }) {
  return (
    <span
      data-testid={testId}
      aria-hidden
      className={`absolute -top-1 -right-1.5 grid h-4 min-w-4 place-items-center rounded-full px-1 text-[10px] leading-none font-semibold tabular-nums ring-2 ring-[var(--side)] ${strong ? 'bg-[var(--del-fg)] text-white' : 'bg-fg text-bg'}`}
    >
      {n > 99 ? '99+' : n}
    </span>
  )
}

/** A project's menu (right click): Rename, Change icon…, Remove icon, Remove from the list (the folder stays). */
function ProjectMenu({ project, at, onClose, onChangeIcon }: { project: Project; at: { x: number; y: number }; onClose(): void; onChangeIcon(): void }) {
  const renameProject = useApp((s) => s.renameProject)
  const removeProject = useApp((s) => s.removeProject)
  const [step, setStep] = useState<'menu' | 'rename' | 'remove' | 'agent'>('menu')
  // T31c: the agent of the area's new chats.
  const defaultAgent = useChatAgents((s) => defaultAgentOf(s.defaults, project.id))
  const choices = useAgentChoices(step === 'agent')
  const [name, setName] = useState(project.name)
  const cortexAllowed = useCortex((s) => !s.off.includes(project.id))
  const icon = useAreaIcon(project.id)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const onDown = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && onClose()
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('mousedown', onDown)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('mousedown', onDown)
      window.removeEventListener('keydown', onKey)
    }
  }, [onClose])
  const item = 'w-full rounded-lg px-2.5 py-1 text-left hover:bg-hover'
  return (
    <div ref={box} role="menu" aria-label={T.areaMenu(project.name)} style={{ left: at.x, top: at.y }} className="fixed z-30 w-60 rounded-xl border border-line bg-panel p-1.5 text-[13px] text-fg shadow-lg">
      {step === 'menu' && (
        <>
          <button type="button" role="menuitem" className={item} onClick={() => setStep('rename')}>
            {L.rename}
          </button>
          {/* T22c: the area's icon (the picker; «Remove icon» only when one is set). */}
          <button type="button" role="menuitem" data-testid="change-icon" className={item} onClick={onChangeIcon}>
            {L.changeIcon}
          </button>
          {icon && (
            <button
              type="button"
              role="menuitem"
              data-testid="remove-icon"
              className={item}
              onClick={() => {
                void useAreaIcons.getState().remove(project.id)
                onClose()
              }}
            >
              {L.removeIcon}
            </button>
          )}
          <button type="button" role="menuitem" className={item} onClick={() => setStep('remove')}>
            Remove from the list
          </button>
          {/* T23b: Cortex's pins, opens and new notes in this area (on by default). */}
          <button
            type="button"
            role="menuitemcheckbox"
            aria-checked={cortexAllowed}
            data-testid="cortex-may-act"
            className={`${item} flex items-center gap-2`}
            onClick={() => {
              void useCortex.getState().setAllowed(project.id, !cortexAllowed)
              onClose()
            }}
          >
            <span className="grid size-3.5 place-items-center">{cortexAllowed && <Check className="size-3.5" aria-hidden />}</span>
            {L.cortexMayAct}
          </button>
          <button type="button" role="menuitem" data-testid="default-agent" className={item} onClick={() => setStep('agent')}>
            Default chat agent: {agentLabel(defaultAgent)}
          </button>
        </>
      )}
      {step === 'agent' && (
        <AgentMenu
          label="Default chat agent"
          choices={choices}
          checked={defaultAgent ?? 'claude'}
          onPick={(id) => void useChatAgents.getState().setDefault(project.id, id)}
          onClose={onClose}
          className="w-full"
        />
      )}
      {step === 'rename' && (
        <form
          className="p-1"
          onSubmit={(e) => {
            e.preventDefault()
            if (name.trim()) void renameProject(project.id, name.trim())
            onClose()
          }}
        >
          <input autoFocus aria-label={L.areaName} value={name} onChange={(e) => setName(e.target.value)} className="w-full rounded-lg border border-line bg-bg px-2 py-1 outline-none" />
          <div className="mt-1.5 flex justify-end gap-2">
            <button type="button" className="rounded-full px-2.5 py-0.5 text-muted hover:text-fg" onClick={onClose}>
              {L.cancel}
            </button>
            <button type="submit" className="rounded-full bg-accent px-2.5 py-0.5 text-on-accent">
              {L.rename}
            </button>
          </div>
        </form>
      )}
      {step === 'remove' && (
        <div className="p-1.5 text-[12.5px] leading-5">
          Remove “{project.name}” from Cortex? The folder and its chats stay on disk.
          <div className="mt-1.5 flex justify-end gap-2">
            <button type="button" className="rounded-full px-2.5 py-0.5 text-muted hover:text-fg" onClick={onClose}>
              {L.cancel}
            </button>
            <button
              type="button"
              className="rounded-full bg-fg px-2.5 py-0.5 text-bg"
              onClick={() => {
                void removeProject(project.id)
                onClose()
              }}
            >
              {L.remove}
            </button>
          </div>
        </div>
      )}
    </div>
  )
}

/** Bots in the rail: only pinned, working or looking for you; then «All bots (N)» and «+ New bot». */
function RailBots() {
  const bots = useBotList()
  const selection = useApp((s) => s.selection)
  const select = useApp((s) => s.select)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const setNewOpen = useBots((s) => s.setNewOpen)
  const shown = railBots(bots)
  const total = bots.filter((b) => !b.config.archived).length
  return (
    <>
      {shown.map((v) => {
        const here = selection.kind === 'bot' && selection.id === v.config.id
        return (
          <button
            key={v.config.id}
            type="button"
            data-testid="bot-tile"
            data-label={v.config.name}
            title={`${v.config.name} · ${stateLabel(v)}`}
            aria-label={`${v.config.name} · ${stateLabel(v)}`}
            aria-current={here ? 'page' : undefined}
            onClick={() => select({ kind: 'bot', id: v.config.id })}
            className="group relative flex w-full flex-col items-center gap-1 px-1.5 py-1"
          >
            <span aria-hidden className={`absolute top-1/2 left-0 w-1 -translate-y-1/2 rounded-r-full bg-fg transition-[height,opacity] duration-200 ${here ? 'h-7 opacity-100' : 'h-2 opacity-0 group-hover:opacity-40'}`} />
            <span className={`relative rounded-full ${here ? 'ring-2 ring-fg ring-offset-2 ring-offset-[var(--side)]' : ''} ${v.config.paused ? 'opacity-55' : ''}`}>
              <BotGlyph symbol={v.config.symbol} color={v.config.color} size={40} />
              <StatusDot v={v} />
            </span>
            <span aria-hidden className={`max-w-full truncate text-[10.5px] leading-tight ${here ? 'font-medium text-fg' : 'text-muted'}`}>
              {v.config.name}
            </span>
          </button>
        )
      })}
      <button
        type="button"
        data-testid="all-bots"
        onClick={() => select({ kind: 'bots' })}
        aria-current={selection.kind === 'bots' ? 'page' : undefined}
        title={T.allBotsCount(total)}
        aria-label={T.allBotsCount(total)}
        data-label={L.allBots}
        className={`flex w-full flex-col items-center gap-1 px-1.5 py-1 ${selection.kind === 'bots' ? 'text-fg' : 'text-muted hover:text-fg'}`}
      >
        <span className={`grid size-10 place-items-center rounded-full ${selection.kind === 'bots' ? 'bg-active' : 'bg-hover'}`}>
          <LayoutGrid className="size-4" aria-hidden />
        </span>
        <span aria-hidden className="text-[10.5px] leading-tight">
          {L.allBotsShort} ({total})
        </span>
      </button>
      <button
        type="button"
        onClick={() => setNewOpen(true)}
        disabled={!writable}
        title={writable ? L.newBot : L.readOnly}
        aria-label={L.newBot}
        className="mt-1 grid size-10 place-items-center rounded-full border border-dashed border-line text-muted transition-colors duration-150 hover:border-fg/40 hover:text-fg disabled:opacity-40"
      >
        <Plus className="size-4" aria-hidden />
      </button>
    </>
  )
}

export function Rail() {
  const projects = useApp((s) => s.boot?.projects.projects ?? [])
  const selection = useApp((s) => s.selection)
  const select = useApp((s) => s.select)
  const collapsed = useApp((s) => s.settings.sidebar2Collapsed)
  const toggleSidebar2 = useApp((s) => s.toggleSidebar2)
  const settingsOpen = useApp((s) => s.settingsOpen)
  const updateDot = useUpdates((s) => updateFound(s.view))
  const setSettingsOpen = useApp((s) => s.setSettingsOpen)
  const aboutOpen = useApp((s) => s.aboutOpen)
  const setAboutOpen = useApp((s) => s.setAboutOpen)
  const app = useAppTheme()
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const addProject = useApp((s) => s.addProject)
  const [menu, setMenu] = useState<{ project: Project; x: number; y: number } | null>(null)
  const [picker, setPicker] = useState<Project | null>(null)
  const attentions = useAttention((s) => s.attentions)
  const loud = badgeCount(attentions)
  const urgent = attentions.filter((a) => a.urgent && !a.resolvedAt && a.kind !== 'info').length
  const runningItems = useAttention((s) => s.running)
  const running = runningItems.length
  // T28a (I29): the areas' activity, from the state the events already keep fresh.
  const sessions = useWork((s) => s.sessions)
  const queues = useBots((s) => s.queues)
  // Every area's bot queue once (cheap, in memory in Rust): `bots-changed` then refreshes the known ones.
  const botsApi = useBots((s) => s.api)
  const areaIds = projects
    .filter((p) => !p.missing)
    .map((p) => p.id)
    .join('\n')
  useEffect(() => {
    if (!botsApi || !areaIds) return
    const known = Object.keys(useBots.getState().queues).map((k) => k.toUpperCase())
    for (const id of areaIds.split('\n')) if (!known.includes(id.toUpperCase())) void useBots.getState().loadQueue(id)
  }, [botsApi, areaIds])

  return (
    <aside aria-label={L.navigation} className="rail relative flex w-[76px] shrink-0 flex-col items-center border-r border-line bg-side">
      <nav className="flex min-h-0 w-full flex-1 flex-col items-center gap-1 overflow-y-auto pt-4 pb-3">
        {app.look !== 'cortex' && (
          <div className="mb-2 grid h-8 place-items-center" title={app.look === 'teamsystem' ? 'TeamSystem theme' : 'SacredSpace theme'}>
            <ThemeMark r={app} size={20} className={app.look === 'teamsystem' ? 'h-7 w-auto text-fg' : ''} />
          </div>
        )}
        <RailButton
          label={T.attentionAria(loud, urgent)}
          short={L.attention}
          active={selection.kind === 'attention'}
          onClick={() => select({ kind: 'attention' })}
          badge={loud > 0 && <Count n={loud} strong={urgent > 0} testId="attention-badge" />}
        >
          <Bell className="size-[18px]" aria-hidden />
        </RailButton>
        <RailButton
          label={T.runningAria(running)}
          tooltip={runningSummary(runningItems)}
          short={L.running}
          active={selection.kind === 'running'}
          onClick={() => select({ kind: 'running' })}
          badge={running > 0 && <Count n={running} testId="running-badge" />}
        >
          <Activity className="size-[18px]" aria-hidden />
        </RailButton>
        <RailButton testId="cortex-entry" label={L.cortexChat} short={L.cortex} active={selection.kind === 'cortex'} onClick={() => select({ kind: 'cortex' })}>
          <Sparkles className="size-[18px]" aria-hidden />
        </RailButton>

        <RailDivider label={L.projects} />
        {projects.map((p) => {
          const here = selection.kind === 'project' && selection.id === p.id
          // The missing-folder mark sits where the dot would: a missing folder has nothing to run.
          const act = p.missing ? null : areaActivity(p.id, { running: runningItems, attentions, sessions, queues })
          const summary = act?.tone ? areaActivitySummary(act) : ''
          return (
            <div
              key={p.id}
              className="relative w-full"
              onContextMenu={(e) => {
                if (!writable) return
                e.preventDefault()
                setMenu({ project: p, x: e.clientX, y: e.clientY })
              }}
            >
            <RailButton
              testId="project-tile"
              label={p.missing ? `${p.name} · ${P.missingFolder}` : p.name}
              tooltip={summary ? `${p.name} · ${summary}` : undefined}
              short={p.name}
              active={here}
              onClick={() => (here && collapsed ? toggleSidebar2() : select({ kind: 'project', id: p.id }))}
              badge={
                p.missing && (
                  <span data-testid="missing-mark" className="absolute -right-1.5 -bottom-1 grid size-4 place-items-center rounded-full bg-panel text-muted ring-2 ring-[var(--side)]">
                    <FolderX className="size-2.5" aria-hidden />
                    <span className="sr-only">{P.missingFolder}</span>
                  </span>
                )
              }
            >
              <AreaMark area={p} variant="rail" />
            </RailButton>
            {act?.tone && (
              // Over the tile's corner, a sibling of the tile (no button inside a button): «Running»,
              // this area only.
              <button
                type="button"
                data-testid="area-dot-button"
                title={T.areaActivity(p.name, summary)}
                aria-label={T.areaActivityOpen(p.name, summary)}
                onClick={() => select({ kind: 'running', projectId: p.id })}
                className="absolute top-[30px] left-[calc(50%+6px)] grid size-5 place-items-center rounded-full"
              >
                <ActivityDot tone={act.tone} testId="area-dot" corner={false} />
              </button>
            )}
            </div>
          )
        })}
        {projects.length === 0 && <p className="px-2 text-center text-[10.5px] leading-tight text-muted">None</p>}
        <button
          type="button"
          onClick={() => void addProject()}
          disabled={!writable}
          title={writable ? L.addProject : L.readOnly}
          aria-label={L.addProject}
          className="mt-1 grid size-10 place-items-center rounded-2xl border border-dashed border-line text-muted transition-colors duration-150 hover:border-fg/40 hover:text-fg disabled:opacity-40"
        >
          <Plus className="size-4" aria-hidden />
        </button>

        <RailDivider label={L.bots} />
        <RailBots />
      </nav>

      <div className="relative flex w-full flex-col items-center gap-1 border-t border-line pt-3 pb-4">
        <button
          type="button"
          onClick={toggleSidebar2}
          title={`${collapsed ? 'Open' : 'Close'} the sidebar (${shortcutText('⌘B')})`}
          aria-label={`${collapsed ? 'Open' : 'Close'} the sidebar`}
          aria-keyshortcuts="Meta+B"
          className="grid size-10 place-items-center rounded-2xl text-muted transition-colors duration-150 hover:bg-hover hover:text-fg"
        >
          {collapsed ? <PanelLeftOpen className="size-[18px]" aria-hidden /> : <PanelLeftClose className="size-[18px]" aria-hidden />}
        </button>
        <button
          type="button"
          data-settings-toggle
          onClick={() => setSettingsOpen(!settingsOpen)}
          aria-expanded={settingsOpen}
          aria-haspopup="dialog"
          title={L.settings}
          className={`flex w-full flex-col items-center gap-1 px-1.5 py-1 transition-colors duration-150 ${settingsOpen ? 'text-fg' : 'text-muted hover:text-fg'}`}
        >
          <span className={`relative grid size-10 place-items-center rounded-2xl ${settingsOpen ? 'bg-active' : 'hover:bg-hover'}`}>
            <SettingsIcon className="size-[18px]" aria-hidden />
          </span>
          <span className="text-[10.5px] leading-tight">{L.settings}</span>
        </button>
        {/* T25a: an update was found. T35 (I34): the dot is its own button and opens About. */}
        {updateDot && (
          <button
            type="button"
            onClick={() => setAboutOpen(true)}
            title={L.updateFoundDot}
            aria-label={L.updateFoundDot}
            data-testid="update-dot"
            className="absolute bottom-[54px] left-1/2 ml-3 size-3 rounded-full border-2 border-side bg-accent"
          />
        )}
      </div>
      {settingsOpen && <Settings />}
      {aboutOpen && <About />}
      {menu && (
        <ProjectMenu
          project={menu.project}
          at={{ x: menu.x, y: menu.y }}
          onClose={() => setMenu(null)}
          onChangeIcon={() => {
            setPicker(menu.project)
            setMenu(null)
          }}
        />
      )}
      {picker && <AreaIconPicker area={picker} onClose={() => setPicker(null)} />}
    </aside>
  )
}
