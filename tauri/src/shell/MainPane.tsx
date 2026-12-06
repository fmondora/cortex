// Il riquadro principale: una cosa sola, con molta aria. Il progetto apre la sua chat (T1) con la
// scheda Terminale accanto (T2), o una Sessione aperta dalla barra 2; le Attenzioni e «In corso»
// (T3) hanno le loro pagine; la scheda File (T4) e il file accanto alla chat; stato vuoto senza
// progetti.

import { lazy, Suspense, type ReactNode } from 'react'
import { AttentionsPage } from '../attention/AttentionsPage'
import { RunningPage } from '../attention/RunningList'
import { ChatPane } from '../chat/ChatPane'
import { FilesPane, FileView } from '../files/FilesPane'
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
import { L, PROJECT_PANE_TABS, type Tab } from '../ui/labels'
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

// xterm (e WebGL) solo quando serve: l'avvio resta leggero.
const TerminalPane = lazy(() => import('../terminal/TerminalPane').then((m) => ({ default: m.TerminalPane })))

/** La chat, con il file affiancato se ce n'è uno. */
function ChatWithSide({ project }: { project: Project }) {
  const side = useFiles((s) => s.side[project.id] ?? null)
  // Sempre lo stesso contenitore: aprire o chiudere il file non rimonta la chat (scroll, menu).
  return <SideSplit left={<ChatPane project={project} />} right={side ? <FileView key={side} project={project} path={side} embedded /> : null} />
}

/** Chat · Terminale · File · Agenti (e la Sessione aperta): la scheda scelta resta per progetto. Il
 *  tab della Sessione si chiama sempre «Sessione»: il titolo sotto è quello della Sessione o «Nuova
 *  sessione», mai di nuovo il nome del tab. */
function ProjectPane({ project }: { project: Project }) {
  const pid = project.id
  const pane = useWork((s) => s.pane[pid] ?? 'chat')
  const sessionId = useWork((s) => s.currentSession[pid] ?? null)
  const view = useWork((s) => (sessionId ? s.sessions[pid]?.sessions.find((v) => v.session.id === sessionId) : undefined))
  // T11: la Sessione ripresa si mostra quando l'elenco è arrivato (niente «Nuova sessione» di passaggio).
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
          <FilesPane project={project} />
        ) : pane === 'agents' ? (
          <AgenticPane project={project} />
        ) : (
          <ChatWithSide project={project} />
        )}
      </div>
    </div>
  )
}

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
    body = <RunningPage />
  } else if (project) {
    body = <ProjectPane project={project} />
  } else if (count === 0) {
    body = (
      <Empty title={L.noProjects}>
        <p>
          Cortex Tauri reads the Swift app's projects from <span className="font-mono text-[13px] break-all">{dataPath}/projects.json</span>. There are none here.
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
    <main {...themeAttrs(r)} className={`relative flex min-w-0 flex-1 flex-col bg-bg ${(project && selection.kind === 'project') || bot ? 'overflow-hidden' : 'overflow-y-auto'}`}>
      <Warnings />
      <div key={selection.kind === 'project' || selection.kind === 'bot' ? selection.id : selection.kind} className="view-enter min-h-0 flex-1">
        {body}
      </div>
    </main>
  )
}
