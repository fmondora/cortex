// Sidebar 2 beside the Terminal pane (or a Session): «Running now», the Sessions (status, branch) and
// the open Terminals. T21c: the agentic map lives beside the Agents pane (`AgenticSide`).

import { useEffect } from 'react'
import { GitBranch, Plus, SquareTerminal } from 'lucide-react'
import type { Project, SessionView, TerminalInfo } from '../ipc/types'
import { useApp } from '../state/store'
import { pausedLabel, terminalLabel, terminalMode, useWork } from '../state/work'
import { StatusBadge } from './SessionPane'
import { heading } from '../bots/BotSidebar'
import { L, MODE_LABEL, P } from '../ui/labels'

const NO_SESSIONS: SessionView[] = []
const NO_TERMINALS: TerminalInfo[] = []

function Heading({ children }: { children: string }) {
  return <h3 className={`${heading} mt-4 first:mt-0`}>{children}</h3>
}

function TerminalRow({ t, onOpen }: { t: TerminalInfo; onOpen(): void }) {
  const paused = pausedLabel(t)
  return (
    <li className="flex items-center">
      <button type="button" onClick={onOpen} className="flex min-w-0 flex-1 items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[13px] hover:bg-hover" data-paused={paused ? t.terminal.stopReason : undefined}>
        <SquareTerminal className="size-3.5 shrink-0 text-muted" aria-hidden />
        <span className="min-w-0 flex-1 truncate" title={t.terminal.title}>
          {t.terminal.title}
        </span>
        {terminalMode(t) && (
          <span className="shrink-0 text-[11.5px] text-muted" data-testid="row-mode">
            {MODE_LABEL[terminalMode(t)!]}
          </span>
        )}
        <span className="shrink-0 text-[11.5px] text-muted">{terminalLabel(t)}</span>
      </button>
      {/* T10a: when paused, Reopen goes to the terminal (which resumes with --resume). */}
      {paused && (
        <button type="button" onClick={onOpen} className="ml-1 shrink-0 rounded-full border border-line px-2 py-0.5 text-[11.5px] text-muted hover:text-fg">
          {L.reopen}
        </button>
      )}
    </li>
  )
}

function SessionRow({ v, onOpen }: { v: SessionView; onOpen(): void }) {
  return (
    <li>
      <button type="button" onClick={onOpen} className="w-full rounded-lg px-2 py-1.5 text-left hover:bg-hover" data-testid="session-row">
        <span className="flex items-center gap-2">
          <span className="min-w-0 flex-1 truncate text-[13px]" title={v.session.title}>
            {v.session.title}
          </span>
          <StatusBadge status={v.session.status} />
        </span>
        <span className="mt-0.5 flex items-center gap-1 truncate text-[11.5px] text-muted" title={v.diffText ? `${v.session.branch} · ${v.diffText}` : v.session.branch}>
          <GitBranch className="size-3 shrink-0" aria-hidden />
          <span className="truncate font-mono">{v.session.branch}</span>
          {v.diffText && <span className="shrink-0">· {v.diffText}</span>}
        </span>
      </button>
    </li>
  )
}

export function AgentsList({ project }: { project: Project }) {
  const pid = project.id
  const api = useWork((s) => s.api)
  const sessions = useWork((s) => s.sessions[pid]?.sessions ?? NO_SESSIONS)
  const repository = useWork((s) => s.sessions[pid]?.repository ?? true)
  const warning = useWork((s) => s.sessions[pid]?.warning ?? null)
  const terminals = useWork((s) => s.terminals[pid] ?? NO_TERMINALS)
  const writable = useApp((s) => s.boot?.dataDir.writable ?? false)
  const w = useWork.getState()

  useEffect(() => {
    if (!api) return
    void useWork.getState().loadSessions(pid)
    void useWork.getState().loadTerminals(pid)
  }, [api, pid])

  const liveTerminals = terminals.filter((t) => t.status.kind === 'running' || t.status.kind === 'waiting')
  const liveSessions = sessions.filter((s) => s.agentRunning)
  const open = sessions.filter((s) => s.session.status !== 'completed')
  const merged = sessions.filter((s) => s.session.status === 'completed')

  return (
    <div className="text-[13px]">
      <Heading>{L.runningNow}</Heading>
      {liveTerminals.length + liveSessions.length === 0 ? (
        <p className="px-2 text-[12.5px] text-muted">Nothing running.</p>
      ) : (
        <ul>
          {liveSessions.map((v) => (
            <SessionRow key={v.session.id} v={v} onOpen={() => w.openSession(pid, v.session.id)} />
          ))}
          {liveTerminals.map((t) => (
            <TerminalRow key={t.terminal.id} t={t} onOpen={() => w.selectTerminal(pid, t.terminal.id)} />
          ))}
        </ul>
      )}

      <Heading>{L.sessions}</Heading>
      {warning && <p className="mb-1 px-2 text-[12px] text-muted">{warning}</p>}
      {!repository ? (
        <p className="px-2 text-[12.5px] text-muted">{P.notGitRepo}</p>
      ) : (
        <>
          <ul aria-label={L.sessions}>
            {open.map((v) => (
              <SessionRow key={v.session.id} v={v} onOpen={() => w.openSession(pid, v.session.id)} />
            ))}
            {merged.map((v) => (
              <SessionRow key={v.session.id} v={v} onOpen={() => w.openSession(pid, v.session.id)} />
            ))}
          </ul>
          {sessions.length === 0 && <p className="px-2 text-[12.5px] text-muted">No sessions.</p>}
          <button
            type="button"
            data-nav
            disabled={!writable || project.missing}
            onClick={() => {
              useWork.setState({ currentSession: { ...useWork.getState().currentSession, [pid]: null } })
              w.setPane(pid, 'session')
            }}
            className="mt-1 inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[12.5px] text-muted hover:bg-hover hover:text-fg disabled:opacity-40"
          >
            <Plus className="size-3.5" aria-hidden />
            {L.newSession}
          </button>
        </>
      )}

      <Heading>{L.terminals}</Heading>
      <ul aria-label={L.openTerminals}>
        {terminals.map((t) => (
          <TerminalRow key={t.terminal.id} t={t} onOpen={() => w.selectTerminal(pid, t.terminal.id)} />
        ))}
      </ul>
      {terminals.length === 0 && <p className="px-2 text-[12.5px] text-muted">No terminals.</p>}
      <button
        type="button"
        data-nav
        disabled={!writable || project.missing}
        onClick={() => w.newTerminal(pid, 'shell')}
        className="mt-1 inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[12.5px] text-muted hover:bg-hover hover:text-fg disabled:opacity-40"
      >
        <Plus className="size-3.5" aria-hidden />
        {L.newTerminal}
      </button>
    </div>
  )
}
