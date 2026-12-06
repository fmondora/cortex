// T11: with the data folder under /tmp (or $TMPDIR) everything is lost when the Mac restarts. A
// dismissible banner at every launch; never in the smokes (CORTEX_SMOKE).

import { useState } from 'react'
import { TriangleAlert, X } from 'lucide-react'
import { useApp } from '../state/store'
import { L } from '../ui/labels'

/** The yellow line of the temporary folder (banner and Settings › Data). */
export const tempDataText = (path: string) => `Cortex is using a temporary folder (${path}): projects, chats and state are lost when the Mac restarts.`

export function TempDataBanner() {
  const boot = useApp((s) => s.boot)
  const [closed, setClosed] = useState(false)
  if (!boot?.tempDataDir || boot.smoke || closed) return null
  return (
    <div role="status" data-testid="temp-data-banner" className="flex shrink-0 items-center gap-2.5 border-b border-line bg-[var(--warn-bg,rgb(250_204_21/0.18))] px-4 py-2 text-[13px] text-fg">
      <TriangleAlert className="size-3.5 shrink-0 text-muted" aria-hidden />
      <span className="min-w-0 flex-1">{tempDataText(boot.dataDir.path)}</span>
      <button type="button" aria-label={L.closeNotice} onClick={() => setClosed(true)} className="rounded p-0.5 hover:bg-hover">
        <X className="size-3.5" aria-hidden />
      </button>
    </div>
  )
}
