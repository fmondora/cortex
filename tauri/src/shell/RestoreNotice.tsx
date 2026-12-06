// T11: the quiet line of a restore fallback («README.md is gone»), dismissible.

import { X } from 'lucide-react'
import { useResume } from '../state/resume'
import { L } from '../ui/labels'

/** T11: a saved reference that no longer holds (a vanished file): a quiet, dismissible line. */
export function RestoreNotice({ place }: { place: string }) {
  const notice = useResume((s) => s.notice[place] ?? null)
  if (!notice) return null
  return (
    <p role="status" data-testid="restore-notice" className="mx-auto mt-1.5 flex w-fit items-center gap-1.5 rounded-full px-3 py-0.5 text-[12px] text-muted">
      {notice}
      <button type="button" aria-label={L.closeNotice} onClick={() => useResume.getState().dismissNotice(place)} className="rounded p-0.5 hover:bg-hover">
        <X className="size-3" aria-hidden />
      </button>
    </p>
  )
}
