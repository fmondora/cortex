// New Session: task prompt, agent (among the detected ones), optional title. Cortex creates the
// branch `cortex/<slug>` and the worktree and launches the agent there. T18b: the MCP servers added
// in Cortex for the area can be passed to it (Claude Code only); those in the repo's files Claude
// Code reads from the worktree by itself.

import { useEffect, useState } from 'react'
import type { AgentKind, McpChoice, Project } from '../ipc/types'
import { useMcp } from '../state/mcp'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { L, P } from '../ui/labels'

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
  const api = useApp((s) => s.api)
  const registry = useMcp((s) => s.registries[pid])
  const policy = useMcp((s) => s.policy)
  /** Changes the user made, by entry id; the rest follow the policy. */
  const [picks, setPicks] = useState<Record<string, { enabled: boolean; readOnly: boolean }>>({})

  useEffect(() => {
    void useWork.getState().loadAgents(true)
  }, [])
  useEffect(() => {
    if (!api) return
    useMcp.getState().setApi(api)
    void useMcp.getState().load(pid)
  }, [api, pid])
  const addedMcps = (registry?.entries ?? []).filter((e) => e.source === 'added')
  const byDefault = (registry?.policy ?? policy)?.ownAgentsGetAreaMcps ?? true
  const choices: McpChoice[] = addedMcps.map((e) => ({ entryId: e.id, enabled: picks[e.id]?.enabled ?? byDefault, readOnly: picks[e.id]?.readOnly ?? false }))
  const pick = (id: string, p: Partial<{ enabled: boolean; readOnly: boolean }>) => {
    const cur = choices.find((c) => c.entryId === id)
    setPicks({ ...picks, [id]: { enabled: cur?.enabled ?? byDefault, readOnly: cur?.readOnly ?? false, ...p } })
  }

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
            .startSession(pid, prompt, chosen, title.trim() || null, choices.length > 0 ? choices : undefined)
            .finally(() => setStarting(false))
        }}
      >
        <h1 className="text-[22px] font-semibold tracking-tight">{L.newSession}</h1>
        <p className="mt-1 text-[13.5px] leading-6 text-muted">An agent works in a separate worktree, on the cortex/… branch: you review the diff and decide whether to merge it.</p>
        {!repository && <p className="mt-3 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px]">{P.notGitRepoNoSessions}</p>}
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
        {addedMcps.length > 0 && (
          <fieldset className="mt-4" aria-label={L.mcpForSession} data-testid="session-mcp">
            <legend className="text-[13px] font-medium">{L.mcpForSession}</legend>
            {choices.map((c) => {
              const e = addedMcps.find((x) => x.id === c.entryId)!
              return (
                <div key={c.entryId} className="mt-1 flex items-center gap-2 text-[13px]">
                  <input type="checkbox" role="switch" aria-label={`Use ${e.name}`} checked={c.enabled} onChange={(ev) => pick(c.entryId, { enabled: ev.target.checked })} />
                  <span data-verbatim className="min-w-0 flex-1 truncate">
                    {e.name}
                  </span>
                  <label className="flex items-center gap-1 text-[12px] text-muted" title={P.readOnlyGrantHint}>
                    <input type="checkbox" aria-label={`Read-only ${e.name}`} checked={c.readOnly} disabled={!c.enabled} onChange={(ev) => pick(c.entryId, { readOnly: ev.target.checked })} />
                    {L.readOnly}
                  </label>
                </div>
              )
            })}
            <p className="mt-1 text-[12px] text-muted">{P.mcpSessionClaudeOnly}</p>
          </fieldset>
        )}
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
