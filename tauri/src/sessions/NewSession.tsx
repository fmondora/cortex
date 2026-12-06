// New Session: task prompt, agent (among the detected ones), optional title. Cortex creates the
// branch `cortex/<slug>` and the worktree and launches the agent there.

import { useEffect, useState } from 'react'
import type { AgentKind, Project } from '../ipc/types'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L } from '../ui/labels'

export function NewSession({ project }: { project: Project }) {
  const pid = project.id
  const agents = useWork((s) => s.agents)
  const detecting = useWork((s) => s.detecting)
  const repository = useWork((s) => s.sessions[pid]?.repository ?? true)
  const error = useWork((s) => s.errors[`new-session:${pid}`] ?? null)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const [prompt, setPrompt] = useState('')
  const [title, setTitle] = useState('')
  const [agent, setAgent] = useState<AgentKind | ''>('')
  const [starting, setStarting] = useState(false)

  useEffect(() => {
    void useWork.getState().loadAgents(true)
  }, [])

  const available = (agents ?? []).filter((a) => a.detection?.state === 'available' && a.dangerous.length === 0)
  const first: AgentKind | undefined = available.at(0)?.kind
  const chosen: AgentKind | '' = agent || first || ''
  const canStart = writable && repository && !project.missing && prompt.trim() !== '' && chosen !== '' && !starting

  return (
    <div className="h-full overflow-y-auto">
      <form
        className="mx-auto w-full max-w-[var(--read)] px-6 pt-8 pb-10"
        onSubmit={(e) => {
          e.preventDefault()
          if (!canStart || !chosen) return
          setStarting(true)
          void useWork
            .getState()
            .startSession(pid, prompt, chosen, title.trim() || null)
            .finally(() => setStarting(false))
        }}
      >
        <h1 className="text-[22px] font-semibold tracking-tight">{L.newSession}</h1>
        <p className="mt-1 text-[13.5px] leading-6 text-muted">An agent works in a separate worktree, on the cortex/… branch: you review the diff and decide whether to merge it.</p>
        {!repository && <p className="mt-3 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px]">The project is not a git repository: Sessions are not available.</p>}
        <label className="mt-5 block text-[13px] font-medium" htmlFor="session-prompt">
          The task
        </label>
        <textarea
          id="session-prompt"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          rows={6}
          className="mt-1.5 w-full resize-y rounded-xl border border-line bg-panel px-3 py-2 text-[14px] leading-6 outline-none focus:border-accent"
          placeholder="What should the agent do?"
        />
        <div className="mt-3 grid grid-cols-2 gap-3">
          <label className="text-[13px] font-medium">
            Agent
            <select
              aria-label="Agent"
              value={chosen}
              onChange={(e) => setAgent(e.target.value as AgentKind)}
              className="mt-1.5 block w-full rounded-xl border border-line bg-panel px-2.5 py-1.5 text-[13.5px] font-normal"
            >
              {available.length === 0 && <option value="">{detecting ? 'Detecting…' : 'No agent available'}</option>}
              {available.map((a) => (
                <option key={a.kind} value={a.kind}>
                  {a.name}
                </option>
              ))}
            </select>
          </label>
          <label className="text-[13px] font-medium">
            Title (optional)
            <input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              className="mt-1.5 block w-full rounded-xl border border-line bg-panel px-2.5 py-1.5 text-[13.5px] font-normal"
              placeholder="from the first line of the task"
            />
          </label>
        </div>
        {error && (
          <p role="alert" className="mt-3 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px] whitespace-pre-wrap">
            {error}
          </p>
        )}
        <div className="mt-5 flex justify-end">
          <button type="submit" disabled={!canStart} className="rounded-full bg-accent px-4 py-1.5 text-[13.5px] text-on-accent hover:opacity-90 disabled:opacity-40">
            {starting ? 'Starting…' : 'Start the session'}
          </button>
        </div>
      </form>
    </div>
  )
}
