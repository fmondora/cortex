// Il banner in cima quando la cartella dati non si può scrivere, con il motivo in italiano.

import { Lock } from 'lucide-react'
import type { ReadonlyReason } from '../ipc/types'
import { useApp } from '../state/store'

export function readonlyMessage(reason: ReadonlyReason | null): string {
  switch (reason?.kind) {
    case 'realDataProtected':
      return "Dati reali protetti: Cortex Tauri li legge ma non li cambia finché non fai il passaggio (Impostazioni › Dati). Per provare usa CORTEX_DATA_DIR."
    case 'swiftAppRunning':
      return 'Cortex (Swift) è aperto: sola lettura.'
    case 'otherInstance':
      return reason.app === 'swift'
        ? `Cortex (Swift) sta usando questi dati (pid ${reason.pid}): sola lettura.`
        : `Un'altra istanza di Cortex Tauri sta usando questi dati (pid ${reason.pid}): sola lettura.`
    case 'notWritable':
      return 'La cartella dati non è scrivibile: sola lettura.'
    default:
      return 'Sola lettura.'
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
        {sessionOnly && <span className="text-muted"> Le modifiche valgono solo per questa sessione.</span>}
      </span>
    </div>
  )
}
