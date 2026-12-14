// T35 (I34, docs/impl/T35-updates-in-about.md): the in-app About, opened by the menu's «About …» (both
// systems), the rail's update dot and Settings › Updates. It shows the build («0.2.0 · <commit> · <date>»),
// the update found with its notes, Download with progress and Cancel, then Restart now / Later. Nothing
// downloads without the Download click; an inert build shows why and offers nothing (no request either).
// T35c: the notes are plain text labelled «from GitHub, not verified» (the signature does not cover them: L7);
// a failed install is shown after the relaunch (L1).

import { useEffect, useRef, type ReactNode } from 'react'
import type { UpdateView } from '../ipc/types'
import { useApp } from '../state/store'
import { useUpdates } from '../state/updates'
import { L, UPDATES } from '../ui/labels'

const primary = 'rounded-full bg-accent px-3 py-0.5 text-on-accent disabled:opacity-40'
const secondary = 'rounded-full border border-line px-3 py-0.5 hover:bg-hover disabled:opacity-40'

function Note({ children, alert }: { children: ReactNode; alert?: boolean }) {
  return (
    <p role={alert ? 'alert' : undefined} className={`mt-2 text-[11.5px] leading-4 ${alert ? 'text-[var(--del-fg)]' : 'text-muted'}`}>
      {children}
    </p>
  )
}

export type AboutActions = {
  onCheck(): void
  onDownload(): void
  onCancel(): void
  onRestartNow(): void
  onLater(): void
}

/** The About content for a given state (pure: the tests render it directly). */
export function AboutPanel({ view, error, ...on }: { view: UpdateView | null; error: string | null } & AboutActions) {
  if (!view) return <section aria-label={L.about} />
  const s = view.state
  const u = view.update
  const blocked = view.blocked
  const canDownload = !!u && !blocked && (s.kind === 'available' || s.kind === 'refused' || s.kind === 'failed')
  const canCheck = ['idle', 'upToDate', 'available', 'refused', 'failed'].includes(s.kind)
  const showNotes = !!u?.notes && s.kind !== 'installing' && s.kind !== 'recorded'
  return (
    <section aria-label={L.about} className="text-[12.5px]" data-testid="about">
      <p className="font-mono text-[12px]" data-testid="build-line">
        {UPDATES.buildLine(view.currentVersion, view.commit, view.buildDate)}
      </p>
      {!view.configured ? (
        <p className="mt-3" data-testid="updates-state">
          {UPDATES.notConfigured}
        </p>
      ) : (
        <>
          {view.unsignedUpdates && (
            <p className="mt-1 text-muted" data-testid="unsigned-updates">
              {UPDATES.unsigned}
            </p>
          )}
          <p className="mt-3" role="status" data-testid="updates-state">
            {s.kind === 'idle' && UPDATES.idle}
            {s.kind === 'checking' && UPDATES.checking}
            {s.kind === 'upToDate' && UPDATES.upToDate}
            {s.kind === 'available' && u && UPDATES.available(u.version)}
            {s.kind === 'downloading' && UPDATES.downloading(s.received, s.total)}
            {(s.kind === 'refused' || s.kind === 'failed') && s.message}
            {s.kind === 'ready' && u && UPDATES.ready(u.version)}
            {s.kind === 'later' && u && UPDATES.later(u.version)}
            {s.kind === 'installing' && u && UPDATES.installing(u.version)}
            {s.kind === 'recorded' && UPDATES.recorded}
          </p>
          {u && (s.kind === 'refused' || s.kind === 'failed') && <p className="text-muted">{UPDATES.available(u.version)}</p>}
          {s.kind === 'downloading' && (
            <progress
              className="mt-1 h-1.5 w-full accent-[var(--accent)]"
              aria-label={UPDATES.downloading(s.received, s.total)}
              value={s.total ? s.received : undefined}
              max={s.total ?? undefined}
            />
          )}
          {showNotes && (
            <div className="my-2">
              <p className="text-[11px] text-muted">{UPDATES.notesLabel}</p>
              <pre
                className="mt-1 max-h-48 overflow-y-auto whitespace-pre-wrap break-words rounded-lg border border-line bg-bubble px-3 py-2 font-sans text-[12px]"
                data-testid="release-notes"
              >
                {u!.notes!}
              </pre>
            </div>
          )}
          {view.lastInstallError && (
            <Note alert>
              <span data-testid="last-install-error">{view.lastInstallError}</span>
            </Note>
          )}
          {blocked && (
            <Note alert>
              <span data-testid="blocked">{blocked}</span>
            </Note>
          )}
          <div className="mt-3 flex flex-wrap gap-2">
            {canDownload && (
              <button type="button" onClick={on.onDownload} className={primary}>
                {L.download}
              </button>
            )}
            {s.kind === 'downloading' && (
              <button type="button" onClick={on.onCancel} className={secondary}>
                {L.cancel}
              </button>
            )}
            {(s.kind === 'ready' || s.kind === 'later') && (
              <button type="button" onClick={on.onRestartNow} className={primary}>
                {L.restartNow}
              </button>
            )}
            {s.kind === 'ready' && (
              <button type="button" onClick={on.onLater} className={secondary}>
                {L.later}
              </button>
            )}
            {canCheck && (
              <button type="button" onClick={on.onCheck} className={secondary}>
                {L.checkForUpdates}
              </button>
            )}
          </div>
          {(s.kind === 'ready' || s.kind === 'later') && !view.recordsOnly && <Note>{UPDATES.restartNote}</Note>}
          {view.recordsOnly && <Note>{UPDATES.recordsOnly}</Note>}
          <Note>{UPDATES.network}</Note>
        </>
      )}
      {error && <Note alert>{error}</Note>}
    </section>
  )
}

/** The About dialog: over everything, closed by Escape, a click outside or Close. */
export function About() {
  const api = useApp((s) => s.api)
  const setOpen = useApp((s) => s.setAboutOpen)
  const view = useUpdates((s) => s.view)
  const error = useUpdates((s) => s.error)
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (api) void useUpdates.getState().load(api)
  }, [api])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('keydown', onKey)
    ref.current?.focus()
    return () => window.removeEventListener('keydown', onKey)
  }, [setOpen])
  if (!api) return null
  const u = useUpdates.getState()
  return (
    <div className="fixed inset-0 z-50 grid place-items-center bg-black/20" onMouseDown={(e) => e.target === e.currentTarget && setOpen(false)}>
      <div
        ref={ref}
        tabIndex={-1}
        role="dialog"
        aria-label={L.about}
        className="palette-enter w-[420px] max-w-[calc(100vw-2rem)] rounded-2xl border border-line bg-panel p-5 text-left shadow-[0_24px_60px_-20px_rgb(0_0_0/0.35)] outline-none"
      >
        <div className="mb-2 flex items-center justify-between">
          <h2 className="text-[15px] font-semibold">Cortex</h2>
          <button type="button" onClick={() => setOpen(false)} className={secondary}>
            {L.close}
          </button>
        </div>
        <AboutPanel
          view={view}
          error={error}
          onCheck={() => void u.check(api)}
          onDownload={() => void u.download(api)}
          onCancel={() => void u.cancel(api)}
          onRestartNow={() => void u.restartNow(api)}
          onLater={() => void u.later(api)}
        />
      </div>
    </div>
  )
}
