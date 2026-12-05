// Il riquadro principale: una cosa sola, con molta aria. Il progetto apre la sua chat (T1) con la
// scheda Terminale accanto (T2), o una Sessione aperta dalla barra 2; le Attenzioni e «In corso»
// sono ancora vuoti; stato vuoto senza progetti.

import { lazy, Suspense, type ReactNode } from 'react'
import { ChatPane } from '../chat/ChatPane'
import type { Project } from '../ipc/types'
import { NewSession } from '../sessions/NewSession'
import { SessionPane } from '../sessions/SessionPane'
import { useApp, useSelectedProject } from '../state/store'
import { useWork, type Pane } from '../state/work'
import { useThemeFor } from '../themes/ThemeProvider'
import { themeAttrs } from '../themes/theme'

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

const PANES: { value: Pane; label: string }[] = [
  { value: 'chat', label: 'Chat' },
  { value: 'terminal', label: 'Terminale' },
]

/** Chat · Terminale (e la Sessione aperta): la scheda scelta resta per progetto. */
function ProjectPane({ project }: { project: Project }) {
  const pid = project.id
  const pane = useWork((s) => s.pane[pid] ?? 'chat')
  const sessionId = useWork((s) => s.currentSession[pid] ?? null)
  const view = useWork((s) => (sessionId ? s.sessions[pid]?.sessions.find((v) => v.session.id === sessionId) : undefined))
  const tabs = pane === 'session' ? [...PANES, { value: 'session' as Pane, label: view ? 'Sessione' : 'Nuova sessione' }] : PANES
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex justify-center pt-2.5">
        <div role="tablist" aria-label="Riquadro del progetto" className="flex rounded-full bg-hover p-0.5">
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
      <div className="min-h-0 flex-1">
        {pane === 'terminal' ? (
          <Suspense fallback={null}>
            <TerminalPane project={project} />
          </Suspense>
        ) : pane === 'session' ? (
          view ? (
            <SessionPane project={project} view={view} />
          ) : (
            <NewSession project={project} />
          )
        ) : (
          <ChatPane project={project} />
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
  const r = useThemeFor(project?.themeId)

  let body: ReactNode
  if (selection.kind === 'attention') {
    body = (
      <Empty title="Attenzioni">
        <p>Niente che aspetti te. Le Attenzioni vere arrivano in T3.</p>
      </Empty>
    )
  } else if (selection.kind === 'running') {
    body = (
      <Empty title="In corso">
        <p>Niente in esecuzione adesso.</p>
      </Empty>
    )
  } else if (project) {
    body = <ProjectPane project={project} />
  } else if (count === 0) {
    body = (
      <Empty title="Nessun progetto, ancora">
        <p>
          Cortex Tauri legge i progetti dell'app Swift da <span className="font-mono text-[13px] break-all">{dataPath}/projects.json</span>. Qui non ce ne sono.
        </p>
        <p className="mt-2">Aggiungine uno con il + nella barra a sinistra.</p>
      </Empty>
    )
  } else {
    body = (
      <Empty title="Scegli un progetto">
        <p>Dalla barra a sinistra.</p>
      </Empty>
    )
  }

  return (
    <main {...themeAttrs(r)} className={`relative flex min-w-0 flex-1 flex-col bg-bg ${project && selection.kind === 'project' ? 'overflow-hidden' : 'overflow-y-auto'}`}>
      <Warnings />
      <div key={selection.kind === 'project' ? selection.id : selection.kind} className="view-enter min-h-0 flex-1">
        {body}
      </div>
    </main>
  )
}
