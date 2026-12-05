// Il riquadro principale: una cosa sola, con molta aria. Il progetto apre la sua chat (T1);
// le Attenzioni e «In corso» sono ancora vuoti; stato vuoto senza progetti.

import type { ReactNode } from 'react'
import { ChatPane } from '../chat/ChatPane'
import { useApp, useSelectedProject } from '../state/store'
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
    body = <ChatPane project={project} />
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
