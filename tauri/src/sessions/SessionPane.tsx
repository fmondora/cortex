// Il riquadro di una Sessione: stato e branch, log dell'agente, diff a blocchi per file, Approva
// (merge --no-ff nel branch di partenza) e Scarta (con conferma). Riferimento visivo: JobView e
// DiffCard del prototipo.

import { useEffect, useRef } from 'react'
import { ArrowLeft, Check, GitBranch, Square, Trash2 } from 'lucide-react'
import type { DiffFile, Project, SessionStatus, SessionView } from '../ipc/types'
import { useApp } from '../state/store'
import { useWork } from '../state/work'
import { ConfirmButton } from '../shell/ConfirmButton'

export const STATUS_LABEL: Record<SessionStatus, string> = {
  running: 'In corso',
  waiting: 'Ti aspetta',
  completed: 'Completata',
  failed: 'Errore',
  interrupted: 'Interrotta',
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
  const counts = file.binary ? 'binario' : `+${file.added ?? 0} −${file.removed ?? 0}`
  const change = file.change === 'added' ? 'nuovo' : file.change === 'deleted' ? 'eliminato' : 'modificato'
  return (
    <section className="overflow-hidden rounded-xl border border-line bg-panel" data-testid="diff-card" aria-label={`Modifiche a ${file.path}`}>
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
      {file.truncated && <p className="px-3 py-1.5 text-[12px] text-muted">Diff troncato: il file è troppo lungo per mostrarlo tutto.</p>}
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
      {text || 'Nessun output, ancora.'}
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
          Torna alla chat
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

        {view.missingWorktree && !done && <p className="mt-3 text-[13px]">Il worktree della sessione non c'è più: puoi solo scartarla.</p>}
        {done && <p className="mt-3 text-[13px]">Unita in {s.baseBranch}{s.mergeCommit ? ` (${s.mergeCommit.slice(0, 7)})` : ''}.</p>}
        {view.failureLines.length > 0 && (
          <div className="mt-3 rounded-xl border border-line px-3 py-2 text-[12.5px]" role="alert">
            <p className="mb-1 font-medium">L'agente non ha finito: ultime righe</p>
            <pre className="font-mono text-[12px] whitespace-pre-wrap">{view.failureLines.join('\n')}</pre>
          </div>
        )}
        {error && (
          <p role="alert" className="mt-3 rounded-xl border border-line bg-bubble px-3 py-2 text-[13px] leading-5 whitespace-pre-wrap">
            {error}
          </p>
        )}

        <h2 className="mt-6 mb-2 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">Passi</h2>
        <Log text={log} />

        <h2 className="mt-6 mb-2 flex items-baseline gap-2 text-[11px] font-semibold tracking-[0.09em] text-muted uppercase">
          Modifiche
          <span className="font-normal tracking-normal normal-case" data-testid="diff-summary">
            {diff?.text ?? view.diffText ?? ''}
          </span>
        </h2>
        <div className="space-y-3">
          {diff?.files.map((f) => <DiffCard key={f.path} file={f} />)}
          {diff && diff.files.length === 0 && <p className="text-[13px] text-muted">Nessuna modifica rispetto a {s.baseBranch}.</p>}
        </div>

        <div className="mt-6 flex flex-wrap items-center justify-end gap-2">
          {view.agentRunning && (
            <button type="button" onClick={() => void w.stop(s.id)} className="inline-flex items-center gap-1.5 rounded-full border border-line px-4 py-1.5 text-[13px] hover:bg-hover">
              <Square className="size-3.5" aria-hidden />
              Ferma l'agente
            </button>
          )}
          {!done && (
            <ConfirmButton
              label={
                <span className="inline-flex items-center gap-1.5">
                  <Trash2 className="size-3.5" aria-hidden />
                  Scarta
                </span>
              }
              question="Scartare la sessione? Worktree e branch spariscono."
              confirmLabel="Scarta"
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
              Approva e unisci
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
