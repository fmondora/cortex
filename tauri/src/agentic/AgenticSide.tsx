// Sidebar 2 › Agents: the Map of the agentic system (T6), with counts, the first agents and the
// Marketplace. Project and bot have the same «Map» item. A click opens the Agents pane on the right.

import { useEffect } from 'react'
import { ChevronRight, Store, Workflow } from 'lucide-react'
import { useAgentic, type AgenticPage } from '../state/agentic'
import { useWork } from '../state/work'
import { L } from '../ui/labels'

const leaf = 'flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[13px] hover:bg-hover'

export function AgenticSide({ placeId, bot = false }: { placeId: string; bot?: boolean }) {
  const map = useAgentic((s) => s.maps[placeId])
  const api = useAgentic((s) => s.api)
  const pane = useWork((s) => s.pane[placeId])
  const page = useAgentic((s) => s.page[placeId])
  useEffect(() => {
    if (api && !useAgentic.getState().maps[placeId]) void useAgentic.getState().load(placeId)
  }, [api, placeId])
  const open = (p: AgenticPage) => {
    useWork.getState().setPane(placeId, 'agents')
    useAgentic.getState().go(placeId, p)
  }
  const onMap = pane === 'agents' && (!page || page.type === 'map')
  const found = map ? map.instructions.length + map.agents.length + map.mcp.length + map.commands.length + map.skills.length + map.hooks.length + map.plugins.length + map.pipelines.length : 0
  const summary = !map ? 'reading the folder…' : found === 0 ? 'no agentic system found' : `${map.agents.length} ${map.agents.length === 1 ? 'agent' : 'agents'} · ${map.mcp.length} MCP · ${map.instructions.length} ${map.instructions.length === 1 ? 'instruction file' : 'instruction files'}`
  return (
    <div className="mb-4 text-[13px]">
      <button
        type="button"
        aria-current={onMap ? 'page' : undefined}
        onClick={() => open({ type: 'map' })}
        data-testid="open-agentic-map"
        className={`flex w-full items-center gap-2.5 rounded-xl border border-line px-3 py-2.5 text-left transition-colors duration-150 ${onMap ? 'bg-active' : 'bg-panel hover:bg-hover'}`}
      >
        <Workflow className="size-4 text-accent" aria-hidden />
        <span className="min-w-0 flex-1">
          <span className="block text-[14px] font-medium" data-nav>
            {L.map}
          </span>
          <span className="block truncate text-[12px] text-muted" title={summary}>
            {summary}
          </span>
        </span>
        <ChevronRight className="size-3.5 text-muted" aria-hidden />
      </button>
      {map && map.agents.length > 0 && (
        <ul aria-label={L.projectAgents} className="mt-2">
          {map.agents.slice(0, 6).map((a) => (
            <li key={a.path}>
              <button type="button" onClick={() => open({ type: 'agent', path: a.path })} className={`${leaf} ${pane === 'agents' && page?.type === 'agent' && page.path === a.path ? 'bg-active font-medium' : ''}`}>
                <span className="min-w-0 flex-1 truncate" title={a.name}>
                  {a.name}
                </span>
                <span className="shrink-0 text-[11.5px] text-muted">{a.origin === 'marketplace' ? 'marketplace' : a.plugin ? 'plugin' : a.platforms.join(', ')}</span>
              </button>
            </li>
          ))}
          {map.agents.length > 6 && (
            <li>
              <button type="button" onClick={() => open({ type: 'map' })} className={`${leaf} text-muted`}>
                All {map.agents.length}…
              </button>
            </li>
          )}
        </ul>
      )}
      {!bot && (
        <button type="button" onClick={() => open({ type: 'market' })} className={`${leaf} mt-1 text-muted`}>
          <Store className="size-3.5" aria-hidden />
          <span className="flex-1" data-nav>
            {L.marketplace}
          </span>
        </button>
      )}
    </div>
  )
}
