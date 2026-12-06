// The banner at the top when the data folder cannot be written, with the reason.

import { Lock } from 'lucide-react'
import type { ReadonlyReason } from '../ipc/types'
import { useApp } from '../state/store'

export function readonlyMessage(reason: ReadonlyReason | null): string {
  switch (reason?.kind) {
    case 'realDataProtected':
      return 'Real data protected: Cortex Tauri reads it but does not change it until you do the switch-over (Settings › Data). To try things out, use CORTEX_DATA_DIR.'
    case 'swiftAppRunning':
      return 'Cortex (Swift) is open: read-only.'
    case 'otherInstance':
      return reason.app === 'swift'
        ? `Cortex (Swift) is using this data (pid ${reason.pid}): read-only.`
        : `Another instance of Cortex Tauri is using this data (pid ${reason.pid}): read-only.`
    case 'notWritable':
      return 'The data folder is not writable: read-only.'
    default:
      return 'Read-only.'
  }
}

export function ReadOnlyBanner() {
  const data = useApp((s) => s.boot?.dataDir)
  const sessionOnly = useApp((s) => s.sessionOnly)
  if (!data || data.writable) return null
  return (
    <div role="status" className="flex shrink-0 items-center gap-2.5 border-b border-line bg-bubble px-4 py-2 text-[13px] text-fg">
      <Lock className="size-3.5 shrink-0 text-muted" aria-hidden />
      <span className="min-w-0 flex-1">
        {readonlyMessage(data.readonlyReason)}
        {sessionOnly && <span className="text-muted"> Changes last only for this launch.</span>}
      </span>
    </div>
  )
}
