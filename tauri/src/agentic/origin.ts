// Origin and location (T9): two different things. The origin says where an agent or a plugin comes
// from (project file or marketplace); the location says where it runs. A plugin «from marketplace»
// with its files on this Mac is local: «remote» is said only of what really runs elsewhere.

import type { AgentLocation, Origin } from '../ipc/types'

export function originLabel(origin: Origin, marketplace?: string | null): string {
  return origin === 'repo' ? 'in the repo' : marketplace ? `from marketplace ${marketplace}` : 'from marketplace'
}

export function locationLabel(location: AgentLocation): string {
  return location === 'local' ? 'local' : location === 'remote' ? 'remote' : 'not on this Mac'
}

/** «in the repo» · «from marketplace X · local» · «from marketplace X · not on this Mac». */
export function originTag(origin: Origin, location: AgentLocation, marketplace?: string | null): string {
  if (origin === 'repo' && location === 'local') return originLabel(origin)
  return `${originLabel(origin, marketplace)} · ${locationLabel(location)}`
}

/** The marketplace of a `plugin@marketplace` id. */
export function marketOf(pluginId: string | null | undefined): string | null {
  if (!pluginId) return null
  const at = pluginId.lastIndexOf('@')
  return at > 0 ? pluginId.slice(at + 1) : null
}
