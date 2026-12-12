// Sidebar 2, contextual to the area: what belongs to the pane on screen (T21c: the pane's «Chat ·
// Terminal · Knowledge · Agents» is the only switcher): the chats for Chat, the Sessions and terminals
// for Terminal (and a Session), the source groups for Knowledge (the pane then does not repeat them),
// the agentic map and agents for Agents. Then the Bots section and the Theme row.
// It takes the area's theme, like the pane. ⌘B closes and reopens it; its right edge resizes it.

import { useEffect, useState } from 'react'
import { Palette, ShieldAlert, Smile } from 'lucide-react'
import { ChatList } from '../chat/ChatList'
import { AgentsList } from '../sessions/AgentsList'
import { KnowledgeSources } from '../files/KnowledgeSources'
import type { Project } from '../ipc/types'
import { useApp, useSelectedProject } from '../state/store'
import { ThemeMark } from '../themes/marks'
import { useThemeFor } from '../themes/ThemeProvider'
import { isBuiltIn, themeAttrs, themeName } from '../themes/theme'
import { BotSidebar, ProjectBots } from '../bots/BotSidebar'
import { useBot } from '../state/bots'
import { CORTEX_PLACE } from '../chat/cortexRoute'
import { L, P } from '../ui/labels'
import { useWork, type Pane } from '../state/work'
import { AgenticSide } from '../agentic/AgenticSide'
import { Sidebar2Frame } from './Sidebar2Frame'
import { AreaMark } from './AreaMark'
import { AreaIconPicker } from './AreaIconPicker'
import { useAreaIcon } from '../state/areaIcons'
import { useChats } from '../state/chats'

function ThemeRow({ project }: { project: Project }) {
  const themes = useApp((s) => s.boot?.themes ?? [])
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const setProjectTheme = useApp((s) => s.setProjectTheme)
  const r = useThemeFor(project.themeId)
  const id = project.themeId
  const label = id ? themeName(id, themes) : 'Same as the app'
  const drawable = (t: { id: string; custom: boolean; tokens?: unknown }) => isBuiltIn(t.id) || (t.custom && !!t.tokens)
  const unavailable = id !== null && !themes.some((t) => t.id === id && drawable(t))
  return (
    <label
      className="relative flex items-center gap-2 rounded-lg px-3 py-1.5 text-[13px] hover:bg-hover"
      title={unavailable ? 'Theme not available (unknown or invalid): the app theme is used.' : P.areaThemeHint}
    >
      <Palette className="size-3.5 text-muted" aria-hidden />
      <span className="flex-1 shrink-0 text-muted">{L.theme}</span>
      <span className="flex min-w-0 items-center gap-1.5 text-fg" data-testid="project-theme">
        {r.look !== 'cortex' && <ThemeMark r={r} size={12} className="size-3 shrink-0" />}
        <span className="min-w-0 truncate" title={label}>
          {label}
          {unavailable && <span className="text-muted"> (not available)</span>}
        </span>
      </span>
      <select
        aria-label={L.areaTheme}
        disabled={!writable}
        value={id ?? ''}
        onChange={(e) => void setProjectTheme(project.id, e.target.value || null)}
        className="absolute inset-0 cursor-pointer opacity-0 disabled:cursor-not-allowed"
      >
        <option value="">Same as the app</option>
        {themes
          .filter(drawable)
          .map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        {unavailable && <option value={id}>{label} (not available)</option>}
      </select>
    </label>
  )
}

/** T22c: the area's icon, beside its theme: opens the picker (read-only: shown, not editable). */
function IconRow({ project }: { project: Project }) {
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const icon = useAreaIcon(project.id)
  const [open, setOpen] = useState(false)
  return (
    <>
      <button
        type="button"
        data-testid="area-icon-row"
        disabled={!writable}
        title={writable ? L.changeIcon : L.readOnly}
        onClick={() => setOpen(true)}
        className="flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-[13px] hover:bg-hover disabled:cursor-not-allowed disabled:hover:bg-transparent"
      >
        <Smile className="size-3.5 text-muted" aria-hidden />
        <span className="flex-1 shrink-0 text-muted">{L.areaIcon}</span>
        <span className="flex min-w-0 items-center gap-1.5 text-fg">
          {icon ? <AreaMark area={project} size={16} /> : <span className="text-muted">{L.changeIcon}</span>}
        </span>
      </button>
      {open && <AreaIconPicker area={project} onClose={() => setOpen(false)} />}
    </>
  )
}

/** T33: shown only while the area's main folder may host Full chats: «Revoke» forgets the confirmation. */
export function FullModeRow({ project }: { project: Project }) {
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const api = useChats((s) => s.api)
  // Asked again whenever a chat of the area changes mode (the confirmation is given in a chat's menu).
  const fullChats = useChats((s) => (s.indexes[project.id]?.chats ?? []).filter((c) => c.mode === 'full').length)
  const [confirmed, setConfirmed] = useState(false)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    let live = true
    api?.chatFullModeConfirmed(project.id).then(
      (v) => live && setConfirmed(v),
      () => live && setConfirmed(false),
    )
    return () => {
      live = false
    }
  }, [api, project.id, fullChats])
  if (!confirmed) return null
  return (
    <div className="flex items-center gap-2 rounded-lg px-3 py-1.5 text-[13px]" title={P.fullModeAreaHint} data-testid="full-mode-area">
      <ShieldAlert className="size-3.5 text-muted" aria-hidden />
      <span className="flex-1 shrink-0 text-muted">{P.fullModeArea}</span>
      <button
        type="button"
        disabled={!writable}
        className="rounded-md px-1.5 py-0.5 text-fg hover:bg-hover disabled:opacity-60"
        onClick={() =>
          void api?.revokeChatFullMode(project.id).then(
            () => {
              setError(null)
              setConfirmed(false)
            },
            (e: unknown) => setError(String((e as { message?: string })?.message ?? e)),
          )
        }
      >
        {L.revoke}
      </button>
      {error && (
        <span role="alert" className="min-w-0 truncate text-[12px] text-fg" title={error}>
          {error}
        </span>
      )}
    </div>
  )
}

/** What sidebar 2 shows for the pane on screen. */
export type SidebarSection = 'chat' | 'work' | 'files' | 'agents'
export function sidebarSection(pane: Pane | undefined): SidebarSection {
  switch (pane) {
    case 'files':
      return 'files'
    case 'terminal':
    case 'session':
      return 'work'
    case 'agents':
      return 'agents'
    default:
      return 'chat'
  }
}

export function Sidebar2() {
  const project = useSelectedProject()
  const collapsed = useApp((s) => s.settings.sidebar2Collapsed)
  const botId = useApp((s) => (s.selection.kind === 'bot' ? s.selection.id : null))
  const bot = useBot(botId)
  const r = useThemeFor(project?.themeId)
  // T21c: no tabs of its own: it follows the pane (the saved `sidebarTab` is only kept for older builds).
  const section = sidebarSection(useWork((s) => (project ? s.pane[project.id] : undefined)))
  const open = !collapsed && project !== null
  const cortex = useApp((s) => s.selection.kind === 'cortex')
  if (bot) return <BotSidebar key={bot.config.id} v={bot} open={!collapsed} />
  // T23b: the Cortex chat's conversations, like an area's chats.
  if (cortex)
    return (
      <Sidebar2Frame open={!collapsed} theme={themeAttrs(r)}>
        {(width) => (
          <aside aria-label={L.cortexChat} style={{ width }} className={`flex h-full flex-col transition-opacity duration-150 ${collapsed ? 'opacity-0' : 'opacity-100'}`}>
            <div className="px-5 pt-5 pb-3">
              <h2 className="truncate text-[16px] font-semibold tracking-tight">{L.cortex}</h2>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto px-5 pt-1 pb-4" data-testid="cortex-chats">
              <ChatList projectId={CORTEX_PLACE} />
            </div>
          </aside>
        )}
      </Sidebar2Frame>
    )

  return (
    <Sidebar2Frame open={open} theme={themeAttrs(r)}>
      {(width) =>
        project && (
          <aside aria-label={L.projectBar} style={{ width }} className={`flex h-full flex-col transition-opacity duration-150 ${open ? 'opacity-100' : 'opacity-0'}`}>
            <div className="px-5 pt-5 pb-3">
              <h2 className="flex min-w-0 items-center gap-2 text-[16px] font-semibold tracking-tight">
                {r.look !== 'cortex' && <ThemeMark r={r} size={14} className={r.look === 'teamsystem' ? 'h-4 w-auto shrink-0 text-accent' : 'shrink-0'} />}
                <AreaMark area={project} size={22} />
                <span className="truncate" title={project.name}>
                  {project.name}
                </span>
              </h2>
              <p className="truncate text-[12.5px] text-muted" title={project.missing ? P.missingFolder : P.areaKind}>
                {project.missing ? P.missingFolder : P.areaKind}
              </p>
            </div>
            <div aria-label={L.areaContents} role="region" data-testid="sidebar2-content" data-section={section} className="min-h-0 flex-1 overflow-y-auto px-5 pt-1 pb-4">
              {section === 'chat' ? (
                <ChatList projectId={project.id} />
              ) : section === 'work' ? (
                <AgentsList project={project} />
              ) : section === 'agents' ? (
                <AgenticSide placeId={project.id} />
              ) : (
                <KnowledgeSources key={project.id} project={project} actions />
              )}
            </div>
            <div className="max-h-[30%] overflow-y-auto border-t border-line pt-2">
              <ProjectBots project={project} />
            </div>
            <div className="border-t border-line px-2 pt-2 pb-3">
              <IconRow project={project} />
              <ThemeRow project={project} />
              <FullModeRow project={project} />
            </div>
          </aside>
        )
      }
    </Sidebar2Frame>
  )
}
