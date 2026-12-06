// T11: la riga discreta di una ricaduta della ripresa («README.md non c'è più»), richiudibile.

import { X } from 'lucide-react'
import { useResume } from '../state/resume'
import { L } from '../ui/labels'

/** T11: un riferimento salvato che non regge più (un file sparito): una riga discreta, richiudibile. */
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
