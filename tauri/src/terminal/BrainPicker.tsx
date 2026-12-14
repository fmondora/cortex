// T36 (docs/impl/T36-terminal-brain-profiles.md): the one brain picker of the terminals: «+ New terminal», the
// empty state and the terminal header. Each brain: a monogram (no vendor logos), its name, its state (ready,
// needs sign-in, not installed, disabled by the engine probe) with the reason and the fix inline; the
// selected one: its profile and its model, from Rust's lists.

import { useEffect, useRef, useState } from 'react'
import { ChevronDown, RotateCcw } from 'lucide-react'
import type { BrainInfo, BrainState, TerminalBrains, TerminalProgram } from '../ipc/types'
import { BRAIN } from '../ui/labels'

/** `model: null` is the brain's Default, an explicit choice: callers send `''` (Rust's `null` means «the area's»). */
export type BrainPick = { program: TerminalProgram; profile: string; model: string | null }

const MONOGRAM: Record<TerminalProgram, string> = { shell: '>_', claude: 'Cl', codex: 'Cx', grok: 'Gk', qwen: 'Qw', gemini: 'Ge' }

/** Needs sign-in still opens (the program signs in itself); not installed and disabled do not. */
export const canOpen = (b: BrainInfo) => b.state === 'ready' || b.state === 'needsSignIn'

const STATE_CLASS: Record<BrainState, string> = {
  ready: 'text-muted',
  needsSignIn: 'text-accent',
  notInstalled: 'text-muted',
  disabled: 'text-muted line-through',
}

export function Monogram({ program }: { program: TerminalProgram }) {
  return (
    <span aria-hidden className="inline-flex size-6 shrink-0 items-center justify-center rounded-md border border-line bg-bubble font-mono text-[10.5px] text-fg" data-testid={`monogram-${program}`}>
      {MONOGRAM[program]}
    </span>
  )
}

/** The pick a brain starts from: the current one (header), else the area's remembered one, else its default. */
export function initialPick(brains: TerminalBrains, program: TerminalProgram, current?: Partial<BrainPick>): BrainPick {
  const b = brains.brains.find((x) => x.program === program)
  const remembered = brains.areaDefault?.program === program ? brains.areaDefault : null
  const fits = (id?: string | null) => (id && b?.profiles.some((p) => p.id === id) ? id : null)
  const model = current?.model ?? remembered?.model ?? null
  return {
    program,
    profile: fits(current?.profile) ?? fits(remembered?.profile) ?? b?.defaultProfile ?? 'default',
    model: model && b?.models.includes(model) ? model : null,
  }
}

export function BrainPicker({
  brains,
  initial,
  actionLabel,
  onPick,
  onDetect,
  busy,
}: {
  brains: TerminalBrains
  initial: BrainPick
  actionLabel: string
  onPick(pick: BrainPick): void
  /** «Detect again» after a fix (agents' detection, forced). */
  onDetect?(): void
  busy?: boolean
}) {
  const [pick, setPick] = useState<BrainPick>(initial)
  const [fixShown, setFixShown] = useState<TerminalProgram | null>(null)
  const selected = brains.brains.find((b) => b.program === pick.program)
  const select = (program: TerminalProgram) => setPick(program === pick.program ? pick : initialPick(brains, program))
  return (
    <div className="text-[13px]" data-testid="brain-picker">
      <div role="radiogroup" aria-label={BRAIN.brain} className="flex flex-col gap-0.5">
        {brains.brains.map((b) => (
          <div key={b.program} className={`rounded-lg ${b.program === pick.program ? 'bg-hover' : ''}`}>
            <button
              type="button"
              role="radio"
              aria-checked={b.program === pick.program}
              onClick={() => select(b.program)}
              className="flex w-full items-center gap-2 rounded-lg px-2 py-1 text-left hover:bg-hover"
              data-testid={`brain-${b.program}`}
            >
              <Monogram program={b.program} />
              <span className="min-w-0 flex-1 truncate">{b.label}</span>
              <span className={`shrink-0 text-[11px] ${STATE_CLASS[b.state]}`} data-testid={`brain-state-${b.program}`}>
                {BRAIN.state[b.state]}
              </span>
            </button>
            {b.state !== 'ready' && b.program === pick.program && (
              <div className="px-2 pb-1.5 pl-10 text-[11.5px] text-muted" data-testid={`brain-reason-${b.program}`}>
                {b.reason && <p>{b.reason}</p>}
                {b.fix && (
                  <div className="mt-1 flex flex-wrap items-center gap-2">
                    <button type="button" onClick={() => setFixShown(fixShown === b.program ? null : b.program)} className="rounded-full border border-line px-2 py-0.5 text-fg hover:bg-hover" data-testid={`brain-fix-${b.program}`}>
                      {BRAIN.fix[b.fix.kind]}
                    </button>
                    {onDetect && (
                      <button type="button" disabled={busy} onClick={onDetect} className="inline-flex items-center gap-1 rounded-full px-2 py-0.5 hover:text-fg disabled:opacity-40" data-testid="brain-detect">
                        <RotateCcw className="size-3" aria-hidden />
                        {BRAIN.detectAgain}
                      </button>
                    )}
                  </div>
                )}
                {b.fix && fixShown === b.program && (
                  <p className="mt-1 rounded-md bg-bubble px-2 py-1 font-mono text-[11px] text-fg select-text" data-testid={`brain-fix-text-${b.program}`}>
                    {b.fix.text}
                  </p>
                )}
              </div>
            )}
          </div>
        ))}
      </div>
      {selected && (
        <div className="mt-1.5 flex flex-wrap items-center gap-1.5 border-t border-line px-1 pt-1.5">
          {selected.profiles.length > 1 && (
            <label className="flex min-w-0 items-center gap-1 text-[12px] text-muted">
              {BRAIN.profile}
              <select aria-label={BRAIN.profile} value={pick.profile} onChange={(e) => setPick({ ...pick, profile: e.target.value })} className="min-w-0 rounded-md border border-line bg-bg px-1.5 py-0.5 text-[12.5px] text-fg" data-testid="brain-profile">
                {selected.profiles.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.user ? `${p.label} · ${BRAIN.yours}` : p.label}
                  </option>
                ))}
              </select>
            </label>
          )}
          {selected.models.length > 0 && (
            <label className="flex min-w-0 items-center gap-1 text-[12px] text-muted">
              {BRAIN.model}
              <select aria-label={BRAIN.model} value={pick.model ?? ''} onChange={(e) => setPick({ ...pick, model: e.target.value || null })} className="min-w-0 rounded-md border border-line bg-bg px-1.5 py-0.5 text-[12.5px] text-fg" data-testid="brain-model">
                <option value="">{BRAIN.defaultModel}</option>
                {selected.models.map((m) => (
                  <option key={m} value={m}>
                    {m}
                  </option>
                ))}
              </select>
            </label>
          )}
          <span className="flex-1" />
          <button type="button" disabled={busy || !canOpen(selected)} onClick={() => onPick(pick)} className="rounded-full bg-accent px-3 py-0.5 text-[12.5px] text-on-accent hover:opacity-90 disabled:opacity-40" data-testid="brain-go">
            {actionLabel}
          </button>
        </div>
      )}
    </div>
  )
}

/** A popover holding the picker (the header's brain button and «+ New terminal»). */
export function BrainPopover({
  label,
  disabled,
  testId,
  width = 300,
  children,
}: {
  label: React.ReactNode
  disabled?: boolean
  testId: string
  width?: number
  children(close: () => void): React.ReactNode
}) {
  const [open, setOpen] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => box.current && !box.current.contains(e.target as Node) && setOpen(false)
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('mousedown', onDown)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('mousedown', onDown)
      window.removeEventListener('keydown', onKey)
    }
  }, [open])
  return (
    <div ref={box} className="relative">
      <button type="button" disabled={disabled} aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen(!open)} className="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[12.5px] text-muted hover:bg-hover hover:text-fg disabled:opacity-40" data-testid={testId}>
        {label}
        <ChevronDown className="size-3" aria-hidden />
      </button>
      {open && (
        <div role="dialog" aria-label={BRAIN.brain} style={{ width }} className="absolute top-full right-0 z-30 mt-1 rounded-xl border border-line bg-panel p-1.5 text-fg shadow-lg">
          {children(() => setOpen(false))}
        </div>
      )}
    </div>
  )
}
