// Origine e luogo (T9): due cose distinte. L'origine dice da dove viene un agente o un plugin (file
// del progetto o marketplace); il luogo dice dove gira. Un plugin «da marketplace» con i file su
// questo Mac è locale: «remoto» si dice solo di ciò che gira davvero fuori.

import type { AgentLocation, Origin } from '../ipc/types'

export function originLabel(origin: Origin, marketplace?: string | null): string {
  return origin === 'repo' ? 'nel repo' : marketplace ? `da marketplace ${marketplace}` : 'da marketplace'
}

export function locationLabel(location: AgentLocation): string {
  return location === 'local' ? 'locale' : location === 'remote' ? 'remoto' : 'non su questo Mac'
}

/** «nel repo» · «da marketplace X · locale» · «da marketplace X · non su questo Mac». */
export function originTag(origin: Origin, location: AgentLocation, marketplace?: string | null): string {
  if (origin === 'repo' && location === 'local') return originLabel(origin)
  return `${originLabel(origin, marketplace)} · ${locationLabel(location)}`
}

/** Il marketplace di un id `plugin@marketplace`. */
export function marketOf(pluginId: string | null | undefined): string | null {
  if (!pluginId) return null
  const at = pluginId.lastIndexOf('@')
  return at > 0 ? pluginId.slice(at + 1) : null
}
