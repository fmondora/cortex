// Barra 2, contestuale al progetto: Chat · File · Agenti (l'ordine del riquadro, senza Terminale), la
// sezione Bot e la riga Tema.
// Prende il tema del progetto, come il riquadro. ⌘B la chiude e la riapre.

import { useEffect } from 'react'
import { Palette } from 'lucide-react'
import { ChatList } from '../chat/ChatList'
import { AgentsList } from '../sessions/AgentsList'
import { FileTree } from '../files/FileTree'
import { NewNoteMenu, openInPane, openQuickOpen, preloadEditor } from '../files/FilesPane'
import type { Project } from '../ipc/types'
import { useApp, useSelectedProject } from '../state/store'
import { ThemeMark } from '../themes/marks'
import { useThemeFor } from '../themes/ThemeProvider'
import { isBuiltIn, themeAttrs, themeName } from '../themes/theme'
import { BotSidebar, ProjectBots } from '../bots/BotSidebar'
import { useBot } from '../state/bots'
import { L, SIDEBAR_TABS } from '../ui/labels'
import { useResume } from '../state/resume'

type Tab = (typeof SIDEBAR_TABS)[number]['value']

/** File nella barra 2: albero compatto, «Apri veloce» e «Nuova nota». Un clic apre nel riquadro. */
function FilesSection({ project }: { project: Project }) {
  useEffect(() => preloadEditor(), [])
  return (
    <div>
      <div className="mb-2 flex items-center gap-1">
        <button type="button" onClick={openQuickOpen} className="flex flex-1 items-center gap-2 rounded-lg px-2 py-1 text-left text-[12.5px] text-muted hover:bg-hover hover:text-fg">
          <span data-nav>{L.quickOpen}</span> <kbd className="rounded bg-hover px-1 font-sans text-[11px]">⌘P</kbd>
        </button>
        <NewNoteMenu project={project} compact />
      </div>
      <FileTree projectId={project.id} projectName={project.name} compact onOpen={(p) => openInPane(project.id, p)} />
    </div>
  )
}

function ThemeRow({ project }: { project: Project }) {
  const themes = useApp((s) => s.boot?.themes ?? [])
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const setProjectTheme = useApp((s) => s.setProjectTheme)
  const r = useThemeFor(project.themeId)
  const id = project.themeId
  const label = id ? themeName(id, themes) : "Come l'app"
  const drawable = (t: { id: string; custom: boolean; tokens?: unknown }) => isBuiltIn(t.id) || (t.custom && !!t.tokens)
  const unavailable = id !== null && !themes.some((t) => t.id === id && drawable(t))
  return (
    <label
      className="relative flex items-center gap-2 rounded-lg px-3 py-1.5 text-[13px] hover:bg-hover"
      title={unavailable ? 'Tema non disponibile (sconosciuto o non valido): si usa quello dell’app.' : 'Il tema del progetto: vale per il riquadro e per questa barra.'}
    >
      <Palette className="size-3.5 text-muted" aria-hidden />
      <span className="flex-1 text-muted">{L.theme}</span>
      <span className="flex items-center gap-1.5 text-fg" data-testid="project-theme">
        {r.look !== 'cortex' && <ThemeMark r={r} size={12} className="size-3" />}
        {label}
        {unavailable && <span className="text-muted"> (non disponibile)</span>}
      </span>
      <select
        aria-label="Tema del progetto"
        disabled={!writable}
        value={id ?? ''}
        onChange={(e) => void setProjectTheme(project.id, e.target.value || null)}
        className="absolute inset-0 cursor-pointer opacity-0 disabled:cursor-not-allowed"
      >
        <option value="">Come l'app</option>
        {themes
          .filter(drawable)
          .map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        {unavailable && <option value={id}>{label} (non disponibile)</option>}
      </select>
    </label>
  )
}

export function Sidebar2() {
  const project = useSelectedProject()
  const collapsed = useApp((s) => s.settings.sidebar2Collapsed)
  const botId = useApp((s) => (s.selection.kind === 'bot' ? s.selection.id : null))
  const bot = useBot(botId)
  const r = useThemeFor(project?.themeId)
  // T11: il tab resta per progetto (e si ricorda alla riapertura).
  const tab: Tab = useResume((s) => (project ? s.sidebarTab[project.id] : undefined) ?? 'chat')
  const setTab = (t: Tab) => project && useResume.getState().setSidebarTab(project.id, t)
  const open = !collapsed && project !== null
  if (bot) return <BotSidebar key={bot.config.id} v={bot} open={!collapsed} />

  return (
    <div
      inert={!open}
      data-testid="sidebar2"
      data-open={open}
      {...themeAttrs(r)}
      className={`shrink-0 overflow-hidden border-line bg-side transition-[width] duration-200 ease-out ${open ? 'w-[280px] border-r' : 'w-0'}`}
    >
      {project && (
        <aside aria-label={L.projectBar} className={`flex h-full w-[280px] flex-col transition-opacity duration-150 ${open ? 'opacity-100' : 'opacity-0'}`}>
          <div className="px-5 pt-5 pb-3">
            <h2 className="flex min-w-0 items-center gap-2 text-[16px] font-semibold tracking-tight">
              {r.look !== 'cortex' && <ThemeMark r={r} size={14} className={r.look === 'teamsystem' ? 'h-4 w-auto shrink-0 text-accent' : 'shrink-0'} />}
              <span className="truncate">{project.name}</span>
            </h2>
            <p className="truncate text-[12.5px] text-muted">{project.missing ? 'cartella mancante' : 'progetto'}</p>
          </div>
          <div className="px-4 pb-2">
            <div role="tablist" aria-label={L.projectSections} className="flex rounded-full bg-hover p-0.5">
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
              <ChatList projectId={project.id} />
            ) : tab === 'agents' ? (
              <AgentsList project={project} />
            ) : (
              <FilesSection key={project.id} project={project} />
            )}
          </div>
          <div className="max-h-[30%] overflow-y-auto border-t border-line pt-2">
            <ProjectBots project={project} />
          </div>
          <div className="border-t border-line px-2 pt-2 pb-3">
            <ThemeRow project={project} />
          </div>
        </aside>
      )}
    </div>
  )
}
