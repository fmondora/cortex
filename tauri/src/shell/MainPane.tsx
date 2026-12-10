// The main pane: one thing only, with plenty of room. A project opens its chat (T1) with the Terminal
// tab beside it (T2), or a Session opened from sidebar 2; Attention and «Running» (T3) have their own
// pages; the Knowledge tab (T4 Files, T18a Knowledge) and the file next to the chat; an empty state
// without projects.

import { lazy, Suspense, type ReactNode } from 'react'
import { AttentionsPage } from '../attention/AttentionsPage'
import { RunningPage } from '../attention/RunningList'
import { ChatPane } from '../chat/ChatPane'
import { CORTEX_PLACE } from '../chat/cortexRoute'
import { KnowledgePane, FileView } from '../files/FilesPane'
import { SideSplit } from '../files/SideSplit'
import { useFiles } from '../state/files'
import type { Project } from '../ipc/types'
import { NewSession } from '../sessions/NewSession'
import { SessionPane } from '../sessions/SessionPane'
import { useApp, useSelectedProject } from '../state/store'
import { useWork, type Pane } from '../state/work'
import { useThemeFor } from '../themes/ThemeProvider'
import { themeAttrs } from '../themes/theme'
import { AllBots } from '../bots/AllBots'
import { BotPane } from '../bots/BotPane'
import { useBot } from '../state/bots'
import { AgenticPane } from '../agentic/AgenticPane'
import { L, P, PROJECT_PANE_TABS, type Tab } from '../ui/labels'
import { RestoreNotice } from './RestoreNotice'

function Empty({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="mx-auto flex h-full w-full max-w-[var(--read)] flex-col justify-center px-10 py-16">
      <h1 className="text-[26px] leading-tight font-semibold tracking-tight">{title}</h1>
      <div className="mt-3 max-w-[520px] text-[15px] leading-7 text-muted">{children}</div>
    </div>
  )
}

function Warnings() {
  const projectsWarning = useApp((s) => s.boot?.projects.warning)
  const settingsWarning = useApp((s) => s.boot?.settingsWarning)
  const saveError = useApp((s) => s.saveError)
  const projectError = useApp((s) => s.projectError)
  const list = [projectsWarning, settingsWarning, saveError, projectError].filter((w): w is string => !!w)
  if (list.length === 0) return null
  return (
    <ul role="alert" className="mx-auto w-full max-w-[var(--read)] px-10 pt-6">
      {list.map((w) => (
        <li key={w} className="rounded-xl border border-line bg-bubble px-4 py-2.5 text-[13px] leading-5">
          {w}
        </li>
      ))}
    </ul>
  )
}

// xterm (and WebGL) only when needed: startup stays light.
const TerminalPane = lazy(() => import('../terminal/TerminalPane').then((m) => ({ default: m.TerminalPane })))

/** The chat, with the file beside it if there is one. */
function ChatWithSide({ project }: { project: Project }) {
  const side = useFiles((s) => s.side[project.id] ?? null)
  // Always the same container: opening or closing the file does not remount the chat (scroll, menus).
  return <SideSplit left={<ChatPane project={project} />} right={side ? <FileView key={side} project={project} path={side} embedded /> : null} />
}

/** Chat · Terminal · Knowledge · Agents (and the open Session): the chosen tab is kept per project. The
 *  Session tab is always called «Session»: the title below is the Session's or «New Session», never
 *  the tab's name again. */
function ProjectPane({ project }: { project: Project }) {
  const pid = project.id
  const pane = useWork((s) => s.pane[pid] ?? 'chat')
  const sessionId = useWork((s) => s.currentSession[pid] ?? null)
  const view = useWork((s) => (sessionId ? s.sessions[pid]?.sessions.find((v) => v.session.id === sessionId) : undefined))
  // T11: the restored Session shows once the list has arrived (no «New Session» in between).
  const sessionsLoaded = useWork((s) => !!s.sessions[pid])
  const tabs: Tab[] = pane === 'session' ? [...PROJECT_PANE_TABS, { value: 'session' as Pane, label: L.session }] : PROJECT_PANE_TABS
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex justify-center pt-2.5">
        <div role="tablist" aria-label={L.projectPane} className="flex rounded-full bg-hover p-0.5">
          {tabs.map((t) => (
            <button
              key={t.value}
              type="button"
              role="tab"
              aria-selected={pane === t.value}
              onClick={() => useWork.getState().setPane(pid, t.value)}
              className={`rounded-full px-3 py-0.5 text-[12.5px] transition-colors duration-150 ${pane === t.value ? 'bg-panel text-fg shadow-sm' : 'text-muted hover:text-fg'}`}
            >
              {t.label}
            </button>
          ))}
        </div>
      </div>
      <RestoreNotice place={pid} />
      <div className="min-h-0 flex-1">
        {pane === 'terminal' ? (
          <Suspense fallback={null}>
            <TerminalPane project={project} />
          </Suspense>
        ) : pane === 'session' ? (
          view ? (
            <SessionPane project={project} view={view} />
          ) : sessionId && !sessionsLoaded ? null : (
            <NewSession project={project} />
          )
        ) : pane === 'files' ? (
          <KnowledgePane project={project} />
        ) : pane === 'agents' ? (
          <AgenticPane project={project} />
        ) : (
          <ChatWithSide project={project} />
        )}
      </div>
    </div>
  )
}

/** T23b: the Cortex chat's place, shown like an area chat without a folder. */
const CORTEX_HOME: Project = { id: CORTEX_PLACE, name: L.cortex, rootPath: '', dateAdded: '', themeId: null, missing: false }

export function MainPane() {
  const selection = useApp((s) => s.selection)
  const count = useApp((s) => s.boot?.projects.projects.length ?? 0)
  const dataPath = useApp((s) => s.boot?.dataDir.path ?? '')
  const project = useSelectedProject()
  const bot = useBot(selection.kind === 'bot' ? selection.id : null)
  const r = useThemeFor(bot ? (bot.config.themeId ?? null) : project?.themeId)

  let body: ReactNode
  if (selection.kind === 'bots') {
    body = <AllBots />
  } else if (selection.kind === 'bot') {
    body = bot ? (
      <BotPane key={bot.config.id} v={bot} />
    ) : (
      <Empty title={L.botNotFound}>
        <p>It may have been deleted or archived. You can find it in “{L.allBots}”.</p>
      </Empty>
    )
  } else if (selection.kind === 'attention') {
    body = <AttentionsPage />
  } else if (selection.kind === 'running') {
    body = <RunningPage projectId={selection.projectId} />
  } else if (selection.kind === 'cortex') {
    body = (
      <div className="flex h-full min-h-0 flex-col" data-testid="cortex-chat" role="region" aria-label={L.cortexChat}>
        <ChatPane project={CORTEX_HOME} />
      </div>
    )
  } else if (project) {
    body = <ProjectPane project={project} />
  } else if (count === 0) {
    body = (
      <Empty title={L.noProjects}>
        <p>
          {P.readsAreasFrom} <span className="font-mono text-[13px] break-all">{dataPath}/projects.json</span>. There are none here.
        </p>
        <p className="mt-2">Add one with the + in the bar on the left.</p>
      </Empty>
    )
  } else {
    body = (
      <Empty title={L.pickProject}>
        <p>From the bar on the left.</p>
      </Empty>
    )
  }

  return (
    <main {...themeAttrs(r)} className={`relative flex min-w-0 flex-1 flex-col bg-bg ${(project && selection.kind === 'project') || bot || selection.kind === 'cortex' ? 'overflow-hidden' : 'overflow-y-auto'}`}>
      <Warnings />
      <div key={selection.kind === 'project' || selection.kind === 'bot' ? selection.id : selection.kind} className="view-enter min-h-0 flex-1">
        {body}
      </div>
    </main>
  )
}
