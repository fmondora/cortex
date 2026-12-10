// A Session's pane: status and branch, agent log, diff in hunks per file, Approve (merge --no-ff
// into the base branch) and Discard (with confirmation). Visual reference: the prototype's JobView
// and DiffCard.

import { useEffect, useRef } from 'react'
import { ArrowLeft, Check, GitBranch, Square, Trash2 } from 'lucide-react'
import type { DiffFile, Project, SessionStatus, SessionView } from '../ipc/types'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { ConfirmButton } from '../shell/ConfirmButton'
import { L } from '../ui/labels'

export const STATUS_LABEL: Record<SessionStatus, string> = {
  running: 'Running',
  waiting: 'Waiting for you',
  completed: 'Completed',
  failed: 'Error',
  interrupted: 'Interrupted',
}

export function StatusBadge({ status }: { status: SessionStatus }) {
  const tone =
    status === 'running'
      ? 'bg-[color-mix(in_srgb,var(--run)_18%,transparent)] text-fg'
      : status === 'waiting'
        ? 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-fg'
        : status === 'failed'
          ? 'bg-[var(--del-bg)] text-[var(--del-fg)]'
          : status === 'completed'
            ? 'bg-[var(--add-bg)] text-[var(--add-fg)]'
            : 'bg-hover text-muted'
  return (
    <span className={`inline-flex shrink-0 items-center rounded-full px-2 py-0.5 text-[11.5px] font-medium ${tone}`} data-testid="session-status">
      {STATUS_LABEL[status]}
    </span>
  )
}

function DiffCard({ file }: { file: DiffFile }) {
  const counts = file.binary ? 'binary' : `+${file.added ?? 0} −${file.removed ?? 0}`
  const change = file.change === 'added' ? 'new' : file.change === 'deleted' ? 'deleted' : 'modified'
  return (
    <section className="overflow-hidden rounded-xl border border-line bg-panel" data-testid="diff-card" aria-label={`Changes to ${file.path}`}>
      <header className="flex items-center gap-2 border-b border-line px-3 py-2 text-[12.5px]">
        <span className="min-w-0 flex-1 truncate font-mono">{file.path}</span>
        <span className="text-muted">{change}</span>
        <span className="font-mono text-muted">{counts}</span>
      </header>
      {file.hunks.map((h) => {
        let oldN = h.oldStart
        let newN = h.newStart
        return (
          <div key={h.header} className="font-mono text-[12px] leading-[1.55]">
            <div className="bg-hover px-3 py-0.5 text-muted">{h.header}</div>
            {h.lines.map((l, i) => {
              const o = l.kind === 'add' ? '' : oldN++
              const n = l.kind === 'del' ? '' : newN++
              const tone = l.kind === 'add' ? 'bg-[var(--add-bg)] text-[var(--add-fg)]' : l.kind === 'del' ? 'bg-[var(--del-bg)] text-[var(--del-fg)]' : ''
              return (
                <div key={i} className={`grid grid-cols-[3rem_3rem_1rem_1fr] ${tone}`}>
                  <span className="pr-2 text-right text-muted select-none">{o}</span>
                  <span className="pr-2 text-right text-muted select-none">{n}</span>
                  <span className="select-none">{l.kind === 'add' ? '+' : l.kind === 'del' ? '−' : ' '}</span>
                  <span className="pr-3 break-all whitespace-pre-wrap">{l.text}</span>
                </div>
              )
            })}
          </div>
        )
      })}
      {file.truncated && <p className="px-3 py-1.5 text-[12px] text-muted">Diff truncated: the file is too long to show in full.</p>}
    </section>
  )
}

function Log({ text }: { text: string }) {
  const ref = useRef<HTMLPreElement>(null)
  useEffect(() => {
    const el = ref.current
    if (el) el.scrollTop = el.scrollHeight
  }, [text])
  return (
    <pre ref={ref} className="max-h-[280px] overflow-auto rounded-xl bg-[var(--term-bg)] px-3 py-2 font-mono text-[12px] leading-[1.5] whitespace-pre-wrap" data-testid="session-log">
      {text || 'No output yet.'}
    </pre>
  )
}

export function SessionPane({ project, view }: { project: Project; view: SessionView }) {
  const s = view.session
  const pid = project.id
  const writable = useApp((st) => st.boot?.dataDir.writable ?? false)
  const log = useWork((st) => st.logs[s.id] ?? '')
  const diff = useWork((st) => st.diffs[s.id])
  const error = useWork((st) => st.errors[s.id] ?? null)
  const errorRef = useRef<HTMLParagraphElement>(null)
  useEffect(() => {
    if (error) errorRef.current?.scrollIntoView?.({ block: 'nearest' })
  }, [error])
  const busy = useWork((st) => st.busy[s.id] ?? false) || view.busy
  const w = useWork.getState()
  const done = s.status === 'completed'
  const canAct = writable && !busy && !view.agentRunning && !done
  const turn = s.agent?.turns[s.agent.turns.length - 1]

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto w-full max-w-[var(--read)] px-6 pt-5 pb-10">
        <button type="button" onClick={() => w.setPane(pid, 'chat')} className="mb-3 inline-flex items-center gap-1 text-[12.5px] text-muted hover:text-fg">
          <ArrowLeft className="size-3.5" aria-hidden />
          {L.returnToChat}
        </button>
        <header className="flex items-start gap-3">
          <div className="min-w-0 flex-1">
            <h1 className="text-[20px] leading-tight font-semibold tracking-tight" data-testid="session-title">
              {s.title}
            </h1>
            <p className="mt-1 flex items-center gap-1.5 text-[12.5px] text-muted">
              <GitBranch className="size-3.5" aria-hidden />
              <span className="font-mono">{s.branch}</span> → <span className="font-mono">{s.baseBranch}</span>
              {s.agent && <span>· {s.agent.providerName}</span>}
            </p>
          </div>
          <StatusBadge status={s.status} />
        </header>

        {turn && (
          <p className="mt-4 rounded-xl border border-line bg-bubble px-3 py-2 text-[13.5px] leading-6 whitespace-pre-wrap" data-testid="session-prompt">
            {turn.prompt}
          </p>
        )}

        {view.missingWorktree && !done && <p className="mt-3 text-[13px]">The session's worktree is gone: you can only discard it.</p>}
        {done && <p className="mt-3 text-[13px]">Merged into {s.baseBranch}{s.mergeCommit ? ` (${s.mergeCommit.slice(0, 7)})` : ''}.</p>}
        {view.failureLines.length > 0 && (
          <div className="mt-3 rounded-xl border border-line px-3 py-2 text-[12.5px]" role="alert">
            <p className="mb-1 font-medium">The agent did not finish: last lines</p>
            <pre className="font-mono text-[12px] whitespace-pre-wrap">{view.failureLines.join('\n')}</pre>
          </div>
        )}

        <h2 className="mt-6 mb-2 text-[12.5px] font-semibold text-muted">Steps</h2>
        <Log text={log} />

        <h2 className="mt-6 mb-2 flex items-baseline gap-2 text-[12.5px] font-semibold text-muted">
          Changes
          <span className="font-normal tracking-normal normal-case" data-testid="diff-summary">
            {diff?.text ?? view.diffText ?? ''}
          </span>
        </h2>
        <div className="space-y-3">
          {diff?.files.map((f) => <DiffCard key={f.path} file={f} />)}
          {diff && diff.files.length === 0 && <p className="text-[13px] text-muted">No changes compared to {s.baseBranch}.</p>}
        </div>

        {/* Beside the buttons, not at the top: «Approve and merge» sits under a long diff, and a refused
            merge (conflicts, dirty main folder) must show where you clicked. */}
        {error && (
          <p ref={errorRef} role="alert" className="mt-6 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px] leading-5 whitespace-pre-wrap">
            {error}
          </p>
        )}
        <div className="mt-6 flex flex-wrap items-center justify-end gap-2">
          {view.agentRunning && (
            <button type="button" onClick={() => void w.stop(s.id)} className="inline-flex items-center gap-1.5 rounded-full border border-line px-4 py-1.5 text-[13px] hover:bg-hover">
              <Square className="size-3.5" aria-hidden />
              Stop the agent
            </button>
          )}
          {!done && (
            <ConfirmButton
              label={
                <span className="inline-flex items-center gap-1.5">
                  <Trash2 className="size-3.5" aria-hidden />
                  Discard
                </span>
              }
              question="Discard the session? Worktree and branch go away."
              confirmLabel="Discard"
              danger
              disabled={!writable || busy || view.agentRunning}
              onConfirm={() => void w.discard(pid, s.id)}
              className="rounded-full border border-line px-4 py-1.5 text-[13px] hover:bg-hover disabled:opacity-40"
            />
          )}
          {!done && (
            <button
              type="button"
              disabled={!canAct || view.missingWorktree}
              onClick={() => void w.approve(pid, s.id)}
              className="inline-flex items-center gap-1.5 rounded-full bg-accent px-4 py-1.5 text-[13px] text-on-accent hover:opacity-90 disabled:opacity-40"
            >
              <Check className="size-3.5" aria-hidden />
              Approve and merge
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
